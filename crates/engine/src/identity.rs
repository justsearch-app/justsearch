//! Filesystem identity is evidence for an absence, never an identity for a file.
use crate::{
    Result, damage,
    model::{Decoder, Encoder},
    plant,
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Location {
    pub real: PathBuf,
    pub identity: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Observation {
    pub chosen: PathBuf,
    pub root: Location,
    pub mounts: BTreeMap<Vec<u8>, Location>,
}

pub(crate) fn key(id: u64) -> [u8; 9] {
    let mut key = [b'j'; 9];
    key[1..].copy_from_slice(&id.to_be_bytes());
    key
}

impl Observation {
    pub fn encode(&self, at: i128) -> Vec<u8> {
        fn location(out: &mut Encoder, value: &Location) {
            out.b(value.real.as_os_str().as_encoded_bytes());
            out.s(&value.identity);
        }
        let mut out = Encoder::default();
        out.b(self.chosen.as_os_str().as_encoded_bytes());
        location(&mut out, &self.root);
        out.time(at);
        for (path, value) in &self.mounts {
            out.b(path);
            location(&mut out, value);
        }
        out.0
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        Ok(Self::decode_at(bytes)?.0)
    }

    pub(crate) fn decode_at(bytes: &[u8]) -> Result<(Self, i128)> {
        fn location(input: &mut Decoder<'_>) -> Result<Location> {
            let real = super::run::os_path(&input.b()?)?;
            let identity = input.s()?;
            if !real.is_absolute()
                || identity.contains(['\n', '\r', '\0'])
                || !(identity == "unknown"
                    || identity.starts_with("linux ")
                    || identity.starts_with("windows "))
            {
                return Err(damage("folder filesystem observation"));
            }
            Ok(Location { real, identity })
        }
        let mut input = Decoder(bytes);
        let chosen = super::run::os_path(&input.b()?)?;
        if !chosen.is_absolute() {
            return Err(damage("chosen folder of filesystem observation"));
        }
        let root = location(&mut input)?;
        let at = input.time()?;
        let mut mounts = BTreeMap::new();
        while !input.0.is_empty() {
            let path = input.b()?;
            let value = location(&mut input)?;
            let expected =
                path.split(|&b| b == b'/')
                    .try_fold(root.real.clone(), |mut path, name| {
                        path.push(jsr_sys::os_string(name)?);
                        Ok::<_, io::Error>(path)
                    })?;
            if path
                .split(|&b| b == b'/')
                .any(|p| p.is_empty() || p == b"." || p == b"..")
                || path.contains(&0)
                || !value.real.starts_with(&root.real)
                || value.real != expected
                || mounts.insert(path, value).is_some()
            {
                return Err(damage("mounted folder observation"));
            }
        }
        Ok((
            Self {
                chosen,
                root,
                mounts,
            },
            at,
        ))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Found {
    Entries,
    EmptyOrMissing,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Look {
    Present,
    Gone,
    Unseen,
}

pub(crate) fn decide(
    found: Found,
    recorded: Option<&Location>,
    followed: &Path,
    identity: &str,
) -> Look {
    match found {
        Found::Entries => Look::Present,
        Found::EmptyOrMissing
            if recorded.is_some_and(|old| {
                (jsr_settings::same_path(&old.real, followed) || plant("gone-ignores-real-path"))
                    && (identity != "unknown" && old.identity == identity
                        || plant("gone-ignores-identity"))
            }) =>
        {
            Look::Gone
        }
        Found::EmptyOrMissing | Found::Unreadable => Look::Unseen,
    }
}

/// Refuse errors other than absence on the way to the closest extant directory.
/// Also refuse a file or a redirected component on the recorded real path.
pub(crate) fn nearest(real: &Path) -> Option<&Path> {
    for parent in real.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(meta) if meta.is_dir() => {
                return (parent.canonicalize().ok()?.as_path() == parent).then_some(parent);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return None,
        }
    }
    None
}

#[cfg(any(test, windows))]
fn serial(output: &[u8]) -> Option<String> {
    let output = String::from_utf8_lossy(output);
    let mut tokens = output.split_ascii_whitespace().filter(|token| {
        let bytes = token.as_bytes();
        bytes.len() == 9
            && bytes[4] == b'-'
            && bytes[..4]
                .iter()
                .chain(&bytes[5..])
                .all(u8::is_ascii_hexdigit)
    });
    let token = if plant("vol-first-token") {
        tokens.next()
    } else {
        tokens.next_back()
    }?;
    Some(format!("windows {}", token.to_ascii_uppercase()))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        collections::BTreeMap,
        ffi::OsString,
        os::unix::ffi::OsStringExt,
        path::{Path, PathBuf},
    };

    struct Mount {
        number: u64,
        point: PathBuf,
        kind: String,
        source: String,
    }

    #[derive(Default)]
    pub(super) struct Mounts {
        rows: Vec<Mount>,
    }

    fn unescape(bytes: &[u8]) -> Vec<u8> {
        let mut text = Vec::with_capacity(bytes.len());
        let mut rest = bytes;
        while let Some((&byte, tail)) = rest.split_first() {
            if byte == b'\\'
                && let [
                    a @ b'0'..=b'3',
                    b @ b'0'..=b'7',
                    c @ b'0'..=b'7',
                    after @ ..,
                ] = tail
            {
                text.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
                rest = after;
            } else {
                text.push(byte);
                rest = tail;
            }
        }
        text
    }

    impl Mounts {
        pub(super) fn read(bytes: &[u8]) -> Self {
            let mut rows = Vec::new();
            for line in bytes.split(|&b| b == b'\n') {
                let mut fields = line.split(|&b| b == b' ');
                let Some(number) = fields
                    .next()
                    .and_then(|n| std::str::from_utf8(n).ok())
                    .and_then(|n| n.parse().ok())
                else {
                    continue;
                };
                let Some(point) = fields.nth(3) else { continue };
                if !fields.any(|field| field == b"-") {
                    continue;
                }
                let (Some(kind), Some(source)) = (fields.next(), fields.next()) else {
                    continue;
                };
                let (Ok(kind), Ok(source)) =
                    (std::str::from_utf8(kind), std::str::from_utf8(source))
                else {
                    continue;
                };
                let point = PathBuf::from(OsString::from_vec(unescape(point)));
                if point.is_absolute() && !kind.is_empty() && !source.is_empty() {
                    rows.push(Mount {
                        number,
                        point,
                        kind: kind.into(),
                        source: source.into(),
                    });
                }
            }
            Self { rows }
        }

        pub(super) fn points<'a>(
            &'a self,
            root: &'a Path,
        ) -> impl Iterator<Item = (PathBuf, u64)> + 'a {
            self.rows
                .iter()
                .filter(move |row| row.point != root && row.point.starts_with(root))
                .map(|row| (row.point.clone(), row.number))
        }

        pub(super) fn identity(
            &self,
            path: &Path,
            uuids: &BTreeMap<PathBuf, OsString>,
        ) -> Option<String> {
            let matches = self.rows.iter().filter(|row| path.starts_with(&row.point));
            let mount = if super::plant("mountinfo-first-prefix") {
                matches.into_iter().next()
            } else {
                matches.max_by_key(|row| row.point.as_os_str().len())
            }?;
            let source = PathBuf::from(OsString::from_vec(unescape(mount.source.as_bytes())));
            let uuid = uuids
                .get(&source)
                .and_then(|name| name.to_str())
                .unwrap_or("-");
            let identity = format!("linux {} {} {uuid}", mount.kind, mount.source);
            // An unmount can expose an ancestor with the very same identity
            // (e.g. tmpfs over tmpfs). The real path is compared separately,
            // so the length identifies its exact mount prefix, even for
            // non-UTF-8 names. Mount IDs and device numbers can change on return.
            let ambiguous = self.rows.iter().any(|other| {
                other.kind == mount.kind
                    && other.source == mount.source
                    && other.point != mount.point
                    && mount.point.starts_with(&other.point)
            });
            if ambiguous && !super::plant("mount-forgets-matching-ancestor") {
                Some(format!("{identity} at {}", mount.point.as_os_str().len()))
            } else {
                Some(identity)
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn mounts() -> io::Result<linux::Mounts> {
    let source = if cfg!(feature = "planted") {
        std::env::var_os("JSR_TEST_MOUNTINFO").map(PathBuf::from)
    } else {
        None
    };
    fs::read(
        source
            .as_deref()
            .unwrap_or_else(|| Path::new("/proc/self/mountinfo")),
    )
    .map(|bytes| linux::Mounts::read(&bytes))
}

pub(crate) struct Filesystems;

impl Filesystems {
    pub fn below(root: &Path) -> Option<BTreeMap<PathBuf, u64>> {
        #[cfg(target_os = "linux")]
        {
            mounts().ok().map(|mounts| mounts.points(root).collect())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = root;
            Some(BTreeMap::new())
        }
    }

    pub fn identity(path: &Path) -> String {
        #[cfg(target_os = "linux")]
        let identity = mounts().ok().and_then(|mounts| {
            let uuids = fs::read_dir("/dev/disk/by-uuid")
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| Some((entry.path().canonicalize().ok()?, entry.file_name())))
                .collect();
            mounts.identity(path, &uuids)
        });
        #[cfg(windows)]
        let identity = {
            use std::{
                os::windows::process::CommandExt,
                path::{Component, Prefix},
                process::Command,
            };
            (|| {
                let Component::Prefix(prefix) = path.components().next()? else {
                    return None;
                };
                let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
                    return None;
                };
                let system = PathBuf::from(std::env::var_os("SystemRoot")?);
                if !system.is_absolute() {
                    return None;
                }
                let output = Command::new(system.join(r"System32\cmd.exe"))
                    .creation_flags(0x08000000) // CREATE_NO_WINDOW
                    .args(["/d", "/c", "vol", &format!("{}:", char::from(letter))])
                    .output()
                    .ok()?;
                output
                    .status
                    .success()
                    .then(|| serial(&output.stdout))
                    .flatten()
            })()
        };
        #[cfg(not(any(windows, target_os = "linux")))]
        let identity: Option<String> = {
            let _ = path;
            None
        };
        identity.unwrap_or_else(|| "unknown".into())
    }
}

#[cfg(test)]
#[path = "../tests/unit/identity.rs"]
mod tests;
