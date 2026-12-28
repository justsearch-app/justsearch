//! The system's own media parts (Media Foundation), for use inside of a process that `launch` has
//! closed off: one open file in, bare pictures and sound out.
#![allow(unsafe_code)]
use std::{
    cell::Cell,
    ffi::c_void,
    fs::File,
    os::windows::fs::FileExt,
    ptr::null_mut,
    sync::{Mutex, PoisonError},
};
use windows::{
    Win32::{
        Foundation::{
            E_FAIL, E_INVALIDARG, E_NOTIMPL, ERROR_MOD_NOT_FOUND, ERROR_PROC_NOT_FOUND, S_OK,
        },
        Media::MediaFoundation::*,
        System::Com::{
            COINIT_MULTITHREADED, CoInitializeEx, ISequentialStream_Impl, IStream, IStream_Impl,
            LOCKTYPE, STATFLAG, STATSTG, STGC, STGTY_STREAM, STREAM_SEEK, STREAM_SEEK_CUR,
            STREAM_SEEK_END, STREAM_SEEK_SET, StructuredStorage::PROPVARIANT,
        },
    },
    core::{Error, GUID, HRESULT, Ref, Result as Answer, implement},
};
use windows_sys::{
    Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    core::w,
};

/// A picture of 8192 x 8192 points, four bytes each. Nothing larger is taken over.
const MOST_BYTES: u32 = 256 << 20;
/// Answers without anything in them, one after the other, until a file counts as over.
const EMPTY: usize = 10_000;
pub const UNITS: i64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pictures,
    Sound,
}
impl Kind {
    fn stream(self) -> u32 {
        match self {
            Self::Pictures => MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
            Self::Sound => MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
        }
    }
}

/// What the bytes of a picture stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Brightness, then blue and red in turn at half the size, a byte each.
    #[default]
    Nv12,
    /// The same with two bytes each, the higher one last.
    P010,
    /// Blue, green, red and nothing.
    Rgb32,
}
/// In the order they are asked for: most decoders make the first two by themselves, and into
/// the last one the system turns everything, at some cost.
const LAYOUTS: [(Layout, GUID); 3] = [
    (Layout::Nv12, MFVideoFormat_NV12),
    (Layout::P010, MFVideoFormat_P010),
    (Layout::Rgb32, MFVideoFormat_RGB32),
];

/// How the bytes of a picture lie: `height` rows `stride` bytes apart, from below where that is
/// negative. Only the part from `x`, `y` on is seen, `wide` by `high`, and it is still to be
/// turned and to be given square points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub layout: Layout,
    pub height: u32,
    pub stride: i32,
    pub x: u32,
    pub y: u32,
    pub wide: u32,
    pub high: u32,
    pub aspect: (u32, u32),
    pub turn: u32,
    /// The numbers the system has for how its colours are written (`MFVideoTransferMatrix`,
    /// `MFNominalRange`). None where the file does not say.
    pub matrix: Option<u32>,
    pub range: Option<u32>,
}

/// The system's functions, looked up when something plays. Named among those this program needs
/// to start, they would keep all of it from starting on the editions of Windows that come
/// without them, and every closed-off reader of a document would carry them along.
macro_rules! fetched {
    ($(fn $name:ident($($arg:ident: $kind:ty),*) in $library:literal;)*) => {$(
        /// The function of that name in the system's documentation.
        ///
        /// # Safety
        /// As documented there: live objects, and writable places for what comes out.
        #[allow(non_snake_case)]
        unsafe fn $name($($arg: $kind),*) -> Answer<()> {
            type Named = unsafe extern "system" fn($($kind),*) -> HRESULT;
            let name = concat!(stringify!($name), "\0");
            // SAFETY: both names end with a zero. The library is one of the system's own folder
            // and stays loaded. The type is the documented one of this function, and what it is
            // given is up to whoever calls.
            unsafe {
                let library = LoadLibraryExW(w!($library), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if library.is_null() {
                    return Err(Error::from_win32());
                }
                let found = GetProcAddress(library, name.as_ptr()).ok_or_else(Error::from_win32)?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Named>(found)($($arg),*).ok()
            }
        }
    )*};
}
fetched! {
    fn MFStartup(version: u32, flags: u32) in "mfplat.dll";
    fn MFCreateAttributes(made: &mut Option<IMFAttributes>, room: u32) in "mfplat.dll";
    fn MFCreateMediaType(made: &mut Option<IMFMediaType>) in "mfplat.dll";
    fn MFCreateMFByteStreamOnStream(of: Ref<IStream>, made: &mut Option<IMFByteStream>) in "mfplat.dll";
    fn MFGetStrideForBitmapInfoHeader(format: u32, width: u32, made: &mut i32) in "mfplat.dll";
    fn MFCreateSourceReaderFromByteStream(of: Ref<IMFByteStream>, wishes: Ref<IMFAttributes>, made: &mut Option<IMFSourceReader>) in "mfreadwrite.dll";
}
/// Whether this Windows comes without its media parts.
pub fn without(why: &Error) -> bool {
    [ERROR_MOD_NOT_FOUND, ERROR_PROC_NOT_FOUND]
        .iter()
        .any(|code| why.code() == code.to_hresult())
}
fn made<T>(one: Option<T>) -> Answer<T> {
    one.ok_or(Error::from(E_FAIL))
}

/// The open file as the system's parts want it. They ask from threads of their own.
#[implement(IStream)]
struct Bytes {
    file: File,
    length: u64,
    at: Mutex<u64>,
}
impl ISequentialStream_Impl for Bytes_Impl {
    fn Read(&self, into: *mut c_void, bytes: u32, read: *mut u32) -> HRESULT {
        if into.is_null() {
            return E_INVALIDARG;
        }
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: the caller owns `bytes` writable bytes there, for the length of this call.
        // They are set before they are lent out as initialized.
        let into = unsafe {
            std::ptr::write_bytes(into.cast::<u8>(), 0, bytes as usize);
            std::slice::from_raw_parts_mut(into.cast::<u8>(), bytes as usize)
        };
        let mut all = 0;
        while all < into.len() {
            match self.file.seek_read(&mut into[all..], *at) {
                Ok(0) => break,
                Ok(n) => {
                    all += n;
                    *at += n as u64;
                }
                Err(_) => return E_FAIL,
            }
        }
        if !read.is_null() {
            // SAFETY: not null, so a writable count of the caller.
            unsafe { *read = all as u32 };
        }
        S_OK
    }
    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        E_NOTIMPL
    }
}
impl IStream_Impl for Bytes_Impl {
    fn Seek(&self, by: i64, from: STREAM_SEEK, now: *mut u64) -> Answer<()> {
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        let start = match from {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => *at,
            STREAM_SEEK_END => self.length,
            _ => return Err(E_INVALIDARG.into()),
        };
        *at = start
            .checked_add_signed(by)
            .ok_or(Error::from(E_INVALIDARG))?;
        if !now.is_null() {
            // SAFETY: not null, so a writable place of the caller.
            unsafe { *now = *at };
        }
        Ok(())
    }
    fn Stat(&self, told: *mut STATSTG, _: &STATFLAG) -> Answer<()> {
        if told.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let all = STATSTG {
            r#type: STGTY_STREAM.0 as u32,
            cbSize: self.length,
            ..Default::default()
        };
        // SAFETY: not null, so a writable record of the caller, which holds nothing yet.
        unsafe { told.write(all) };
        Ok(())
    }
    fn SetSize(&self, _: u64) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn Commit(&self, _: &STGC) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn Revert(&self) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Answer<()> {
        Err(E_NOTIMPL.into())
    }
    fn Clone(&self) -> Answer<IStream> {
        Err(E_NOTIMPL.into())
    }
}

/// One file, read by the system's parts.
pub struct Reader {
    reader: IMFSourceReader,
    shape: Cell<Shape>,
}

impl Reader {
    pub fn open(file: File) -> Answer<Self> {
        let length = file.metadata()?.len();
        let stream: IStream = Bytes {
            file,
            length,
            at: Mutex::new(0),
        }
        .into();
        // SAFETY: plain calls with live arguments. What they hand out counts its own owners.
        // This process ends with the file, so nothing is shut down before.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let (mut wishes, mut bytes, mut reader) = (None, None, None);
            MFCreateAttributes(&mut wishes, 1)?;
            if let Some(wishes) = &wishes {
                wishes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            }
            MFCreateMFByteStreamOnStream((&Some(stream)).into(), &mut bytes)?;
            MFCreateSourceReaderFromByteStream((&bytes).into(), (&wishes).into(), &mut reader)?;
            let reader = made(reader)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            Ok(Self {
                reader,
                shape: Cell::default(),
            })
        }
    }

    pub fn seconds(&self) -> Option<f64> {
        let source = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
        // SAFETY: live reader; the value is a copy that frees itself.
        let long = unsafe {
            self.reader
                .GetPresentationAttribute(source, &MF_PD_DURATION)
        };
        let long = u64::try_from(&long.ok()?).ok()?;
        (long > 0).then_some(long as f64 / UNITS as f64)
    }

    pub fn has(&self, kind: Kind) -> bool {
        // SAFETY: live reader.
        unsafe { self.reader.GetNativeMediaType(kind.stream(), 0).is_ok() }
    }

    /// Reads only this from now on, as bare pictures or as sound of `rate` samples a second for
    /// two ears, two bytes each. Refused where the system has no part for its coding.
    pub fn choose(&self, kind: Kind, rate: u32) -> Answer<()> {
        let n = kind.stream();
        // SAFETY: live objects and arguments.
        unsafe {
            let mut wanted = None;
            MFCreateMediaType(&mut wanted)?;
            let wanted = made(wanted)?;
            let set = || self.reader.SetCurrentMediaType(n, None, &wanted);
            match kind {
                Kind::Pictures => {
                    wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                    let mut said = Err(E_FAIL.into());
                    for (_, layout) in LAYOUTS {
                        wanted.SetGUID(&MF_MT_SUBTYPE, &layout)?;
                        said = set();
                        if said.is_ok() {
                            break;
                        }
                    }
                    said?;
                }
                Kind::Sound => {
                    wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                    wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                    wanted.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                    wanted.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    set()?;
                }
            }
            self.reader.SetStreamSelection(n, true)?;
        }
        self.look(kind)
    }

    /// How the pictures lie now. A file can change that on its way.
    pub fn shape(&self) -> Shape {
        self.shape.get()
    }

    fn look(&self, kind: Kind) -> Answer<()> {
        if kind == Kind::Sound {
            return Ok(());
        }
        let n = kind.stream();
        // SAFETY: live reader and types. The blob is written into sixteen bytes that are ours.
        unsafe {
            let own = self.reader.GetNativeMediaType(n, 0)?;
            let now = self.reader.GetCurrentMediaType(n)?;
            let pair = |v: u64| ((v >> 32) as u32, v as u32);
            let (width, height) = pair(now.GetUINT64(&MF_MT_FRAME_SIZE)?);
            let made = now.GetGUID(&MF_MT_SUBTYPE)?;
            let layout = LAYOUTS.into_iter().find(|(_, name)| *name == made);
            let (layout, name) = layout.ok_or(Error::from(E_FAIL))?;
            let stride = match now.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                Ok(stride) => stride as i32,
                Err(_) => {
                    let mut stride = 0;
                    MFGetStrideForBitmapInfoHeader(name.data1, width, &mut stride)?;
                    stride
                }
            };
            // What the file says itself counts before what its decoder makes of it.
            let said = |name| {
                [&own, &now]
                    .into_iter()
                    .find_map(|t| t.GetUINT32(name).ok())
            };
            let mut shape = Shape {
                layout,
                matrix: said(&MF_MT_YUV_MATRIX).filter(|n| *n > 0),
                range: said(&MF_MT_VIDEO_NOMINAL_RANGE).filter(|n| *n > 0),
                height,
                stride,
                wide: width,
                high: height,
                aspect: pair(
                    now.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO)
                        .unwrap_or(1 << 32 | 1),
                ),
                turn: own.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0),
                ..Shape::default()
            };
            // Pictures are stored in whole blocks: 1088 rows of which 1080 are seen.
            let mut area = [0u8; 16];
            if now
                .GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None)
                .is_ok()
            {
                let two = |i: usize| u32::from(u16::from_le_bytes([area[i], area[i + 1]]));
                let four =
                    |i: usize| u32::from_le_bytes([area[i], area[i + 1], area[i + 2], area[i + 3]]);
                (shape.x, shape.y) = (two(2), two(6));
                (shape.wide, shape.high) = (four(8), four(12));
            }
            self.shape.set(shape);
        }
        Ok(())
    }

    /// Goes on from the last place before this second at which it can begin.
    pub fn seek(&self, second: f64) -> Answer<()> {
        let at = PROPVARIANT::from((second.max(0.) * UNITS as f64) as i64);
        // SAFETY: live reader and value; no format of its own means hundreds of nanoseconds.
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &at) }
    }

    /// The next picture or piece of sound and when it is due, in `UNITS` of a second. None at
    /// the end.
    pub fn next(&self, kind: Kind) -> Answer<Option<(i64, Vec<u8>)>> {
        let n = kind.stream();
        for _ in 0..EMPTY {
            let (mut flags, mut at, mut sample) = (0, 0, None);
            // SAFETY: live reader, writable places for all three answers.
            unsafe {
                self.reader.ReadSample(
                    n,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut at),
                    Some(&mut sample),
                )?;
            }
            let said = |flag: MF_SOURCE_READER_FLAG| flags & flag.0 as u32 != 0;
            if said(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) {
                self.look(kind)?;
            }
            if let Some(sample) = sample {
                return Ok(Some((at, copied(&sample)?)));
            }
            if said(MF_SOURCE_READERF_ENDOFSTREAM) || said(MF_SOURCE_READERF_ERROR) {
                return Ok(None);
            }
        }
        Ok(None)
    }
}

fn copied(sample: &IMFSample) -> Answer<Vec<u8>> {
    // SAFETY: between Lock and Unlock the system keeps `length` readable bytes at `from`.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut from, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut from, None, Some(&mut length))?;
        let all = if from.is_null() || length > MOST_BYTES {
            Err(E_FAIL.into())
        } else {
            Ok(std::slice::from_raw_parts(from, length as usize).to_vec())
        };
        buffer.Unlock()?;
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fetched! {
        fn NoSuchFunction() in "mfplat.dll";
        fn MFShutdown() in "jsr-no-such.dll";
    }

    #[test]
    fn a_player_and_a_reader_of_documents_are_not_the_same_to_windows() {
        use crate::native::{Rights, identity};
        let own = |rights: Rights| identity(rights.profile()).expect("follows from its name");
        let (reader, player) = (own(Rights::None), own(Rights::Media));
        // SAFETY: two live identities.
        assert_eq!(
            unsafe { windows_sys::Win32::Security::EqualSid(reader.0, player.0) },
            0
        );
    }

    #[test]
    fn a_windows_without_its_media_parts_is_told_from_a_broken_file() {
        // SAFETY: neither is there to be called.
        let told = unsafe { [NoSuchFunction(), MFShutdown()] };
        for why in told {
            assert!(without(&why.expect_err("not there")));
        }
        assert!(!without(&E_FAIL.into()));
    }
}
