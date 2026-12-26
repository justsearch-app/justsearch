//! One native boundary. No parser, document content or path lookup here.
#![allow(unsafe_code)]
use std::{
    ffi::OsStr,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    process::{Command, ExitStatus},
    ptr::{from_ref, null, null_mut},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Isolation::*, *},
    System::{JobObjects::*, Threading::*, WindowsProgramming::*},
};

fn check(ok: i32, action: &str) -> io::Result<()> {
    if ok != 0 {
        return Ok(());
    }
    let cause = io::Error::last_os_error();
    Err(io::Error::other(format!("{action}: {cause}")))
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

struct Sid(PSID);
impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: exactly one successful creation or derivation owns this SID.
        unsafe {
            FreeSid(self.0);
        }
    }
}

const PROFILE: &str = "JustSearch.DocumentReader.1";
/// No reader started although it was tried for a second.
static HOPELESS: AtomicBool = AtomicBool::new(false);

/// The identity the reader runs under. It follows from the name alone.
fn identity() -> io::Result<Sid> {
    let mut sid = null_mut();
    // SAFETY: terminated and live profile name, initialized output pointer that is ours on S_OK.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(wide(PROFILE).as_ptr(), &mut sid) };
    if hr != 0 {
        return Err(io::Error::other(format!("derive profile SID {hr:#x}")));
    }
    Ok(Sid(sid))
}

/// Only where it is missing: while Windows creates a profile, also one that exists, it is gone for
/// a moment for every other program that starts a reader. Says what failed.
fn create_profile() -> Option<String> {
    let name = wide(PROFILE);
    let p = name.as_ptr();
    let mut sid = null_mut();
    // SAFETY: terminated and live profile strings, empty capability list,
    // initialized output pointer. Only S_OK transfers ownership.
    let hr = unsafe { CreateAppContainerProfile(p, p, p, null(), 0, &mut sid) };
    if hr == 0 {
        drop(Sid(sid));
    }
    // HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)
    (!matches!(hr as u32, 0 | 0x800700b7)).then(|| format!("CreateAppContainerProfile {hr:#x}"))
}

fn job() -> io::Result<OwnedHandle> {
    // SAFETY: unnamed private job, owned once on success. Pass a fully initialized
    // limits record with its exact size.
    unsafe {
        let h = CreateJobObjectW(null(), null());
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        let owner = OwnedHandle::from_raw_handle(h);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        check(
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                from_ref(&limits).cast(),
                size_of_val(&limits) as u32,
            ),
            "job limits",
        )?;
        Ok(owner)
    }
}

struct Attributes(Vec<usize>);
impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: query required bytes first, then supply stable pointer-aligned storage.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), count, 0, &mut bytes);
            if bytes == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut buf = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            check(
                InitializeProcThreadAttributeList(buf.as_mut_ptr().cast(), count, 0, &mut bytes),
                "attributes",
            )?;
            Ok(Self(buf))
        }
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: initialized once and all attribute values still live.
        unsafe {
            DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast());
        }
    }
}

// Test the effective opt-out. TokenIsLessPrivilegedAppContainer can fail
// with ERROR_INVALID_PARAMETER even on Windows 11. Never interpret a failed
// API call as a denial. No file or persistent ACL is involved.
fn grants_read(client: &OwnedHandle, descriptor: &str) -> io::Result<bool> {
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    let mut sd = null_mut();
    let mut privileges = PRIVILEGE_SET::default();
    let mut bytes = size_of_val(&privileges) as u32;
    let (mut granted, mut allowed) = (0, 0);
    // One specific object right (read data), no generic bits or privileges.
    const READ: u32 = 1;
    let mapping = GENERIC_MAPPING {
        GenericRead: READ,
        GenericAll: READ,
        ..Default::default()
    };
    // SAFETY: fixed, terminated SDDL with owner and group. The resulting
    // descriptor is live through AccessCheck and released exactly once.
    // The impersonation token and sized output buffers remain live too.
    unsafe {
        check(
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(descriptor).as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ),
            "reader access descriptor",
        )?;
        let result = check(
            AccessCheck(
                sd,
                client.as_raw_handle(),
                READ,
                &mapping,
                &mut privileges,
                &mut bytes,
                &mut granted,
                &mut allowed,
            ),
            "reader AccessCheck",
        );
        LocalFree(sd);
        result?;
    }
    match (allowed != 0, granted) {
        (true, READ) => Ok(true),
        (false, 0) => Ok(false),
        _ => Err(io::Error::other("inconsistent reader access result")),
    }
}

fn is_reader(process: HANDLE) -> io::Result<bool> {
    let mut token = null_mut();
    // SAFETY: live process, writable output, sole ownership on success.
    let token = unsafe {
        check(
            OpenProcessToken(process, TOKEN_QUERY | TOKEN_DUPLICATE, &mut token),
            "open reader token",
        )?;
        OwnedHandle::from_raw_handle(token)
    };
    let (mut ac, mut len) = (0u32, 0);
    // SAFETY: TokenIsAppContainer returns a DWORD. DuplicateToken creates
    // a separate owned token for access checks. No thread impersonates it.
    let client = unsafe {
        check(
            GetTokenInformation(
                token.as_raw_handle(),
                TokenIsAppContainer,
                (&raw mut ac).cast(),
                size_of_val(&ac) as u32,
                &mut len,
            ),
            "query AppContainer",
        )?;
        if len != 4 {
            return Err(io::Error::other("invalid AppContainer flag"));
        }
        if ac == 0 {
            return Ok(false);
        }
        let mut copy = null_mut();
        check(
            DuplicateToken(token.as_raw_handle(), SecurityIdentification, &mut copy),
            "duplicate reader token",
        )?;
        OwnedHandle::from_raw_handle(copy)
    };
    // Both grant the user (Everyone). The package side must accept ALL
    // RESTRICTED APPLICATION PACKAGES but ignore ALL APPLICATION PACKAGES.
    if !grants_read(&client, "O:SYG:SYD:(A;;0x1;;;WD)(A;;0x1;;;S-1-15-2-2)")? {
        return Err(io::Error::other("reader LPAC positive control denied"));
    }
    if grants_read(&client, "O:SYG:SYD:(A;;0x1;;;WD)(A;;0x1;;;S-1-15-2-1)")? {
        return Err(io::Error::other(
            "reader still has ALL APPLICATION PACKAGES access",
        ));
    }
    Ok(true)
}

pub struct Process {
    process: OwnedHandle,
    // The job is never inherited. Close on drop or parent death.
    _job: OwnedHandle,
    pid: u32,
}

impl Process {
    pub fn id(&self) -> u32 {
        self.pid
    }

    pub fn kill(&self) -> io::Result<()> {
        // SAFETY: live handle to our child only.
        check(
            unsafe { TerminateProcess(self.process.as_raw_handle(), 1) },
            "terminate reader",
        )
    }

    pub fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        self.status(0)
    }

    pub fn wait(&self) -> io::Result<ExitStatus> {
        self.status(INFINITE)?
            .ok_or_else(|| io::Error::other("reader wait interrupted"))
    }

    fn status(&self, ms: u32) -> io::Result<Option<ExitStatus>> {
        let h = self.process.as_raw_handle();
        // SAFETY: process handle stays live, valid DWORD out parameter.
        unsafe {
            match WaitForSingleObject(h, ms) {
                WAIT_TIMEOUT => Ok(None),
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    check(GetExitCodeProcess(h, &mut code), "reader status")?;
                    Ok(Some(ExitStatus::from_raw(code)))
                }
                _ => Err(io::Error::last_os_error()),
            }
        }
    }
}

pub fn confined() -> io::Result<bool> {
    // SAFETY: current process pseudo-handle is borrowed only.
    is_reader(unsafe { GetCurrentProcess() })
}

/// All three handles must be dedicated to this launch and are consumed here.
pub fn launch(command: &Command, stdio: [OwnedHandle; 3]) -> io::Result<Process> {
    let super::Parameters {
        app,
        mut cmd,
        env,
        cwd,
    } = super::parameters(command)?;
    let sid = identity()?;
    let owner = job()?;
    let job_handle = owner.as_raw_handle();
    let handles = stdio.each_ref().map(AsRawHandle::as_raw_handle);
    let caps = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        ..Default::default()
    };
    let opt_out = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
    let restricted = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    let mut attrs = Attributes::new(5)?;
    let list = attrs.0.as_mut_ptr().cast();
    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = size_of_val(&si) as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = handles[0];
    si.StartupInfo.hStdOutput = handles[1];
    si.StartupInfo.hStdError = handles[2];
    si.lpAttributeList = list;
    let mut pi = PROCESS_INFORMATION::default();
    let mut no_profile = None;

    for h in handles {
        // SAFETY: owned handles, dropped immediately after process creation.
        check(
            unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) },
            "inherit reader I/O",
        )?;
    }
    // SAFETY: the list, exact typed attribute values and their backing resources
    // outlive CreateProcessW and list deletion. The command line is writable.
    unsafe {
        macro_rules! add {
            ($key:ident, $v:ident) => {
                check(
                    UpdateProcThreadAttribute(
                        list,
                        0,
                        $key as usize,
                        from_ref(&$v).cast(),
                        size_of_val(&$v),
                        null_mut(),
                        null(),
                    ),
                    stringify!($key),
                )?
            };
        }
        add!(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles);
        add!(PROC_THREAD_ATTRIBUTE_JOB_LIST, job_handle);
        add!(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, restricted);
        add!(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, caps);
        add!(
            PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
            opt_out
        );
        // Without the profile Windows finds no file (error 2), and with half of it no environment
        // (203). Another program may be creating it at this moment, so this is tried for about a
        // second, creating it now and then. Where a whole second did not help, the next files do
        // not wait for it either, until a reader starts again.
        let most = if HOPELESS.load(Relaxed) { 1 } else { 50 };
        let mut tries = 0;
        while CreateProcessW(
            app.as_ptr(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            1,
            DETACHED_PROCESS
                | CREATE_UNICODE_ENVIRONMENT
                | EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED,
            env.as_ptr().cast(),
            cwd.as_ptr(),
            &si.StartupInfo,
            &mut pi,
        ) == 0
        {
            let why = io::Error::last_os_error();
            if !matches!(why.raw_os_error(), Some(2 | 203)) || tries == most {
                if tries == most {
                    HOPELESS.store(true, Relaxed);
                }
                let profile = no_profile.map_or_else(String::new, |p| format!(", {p}"));
                return Err(io::Error::other(format!("CreateProcessW: {why}{profile}")));
            }
            if tries % 10 == 2 || most == 1 {
                no_profile = create_profile();
            }
            tries += 1;
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    HOPELESS.store(false, Relaxed);
    drop(attrs);
    drop(stdio);
    // SAFETY: CreateProcessW transferred both handles on success. No child
    // code runs until the token and job checks pass. Any early return drops
    // the kill-on-close job, including for a still-suspended process.
    unsafe {
        let process = OwnedHandle::from_raw_handle(pi.hProcess);
        let thread = OwnedHandle::from_raw_handle(pi.hThread);
        let h = process.as_raw_handle();
        if !is_reader(h)? {
            return Err(io::Error::other("missing LPAC token"));
        }
        let mut inside = 0;
        check(
            IsProcessInJob(h, job_handle, &mut inside),
            "query reader job",
        )?;
        if inside == 0 {
            return Err(io::Error::other("missing reader job"));
        }
        if ResumeThread(thread.as_raw_handle()) != 1 {
            return Err(io::Error::other("resume reader"));
        }
        Ok(Process {
            process,
            _job: owner,
            pid: pi.dwProcessId,
        })
    }
}

/// What the window has to know of the web view's own processes, and ending the one that draws.
#[cfg(feature = "page")]
pub mod page {
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        time::Duration,
    };
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_RENDERER, ICoreWebView2,
            ICoreWebView2Environment, ICoreWebView2Environment8,
        },
        ProcessFailedEventHandler,
    };
    use windows::core::Interface;
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{
                K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
                TerminateProcess,
            },
        },
    };

    /// Brings the window of another start of this program to the front, if it still is that
    /// process's, can be seen and answers. The person asked for this start, so it may do that.
    pub fn come_forward(window: isize, process: u32) -> bool {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{
                GetLastActivePopup, GetWindowThreadProcessId, IsHungAppWindow, IsIconic,
                IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
            },
        };
        let window = HWND(window as *mut _);
        let mut owner = 0;
        // SAFETY: each call takes any value for a window and says no for one that isn't there;
        // `owner` outlives the call that writes it.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner != process
                || !IsWindowVisible(window).as_bool()
                || IsHungAppWindow(window).as_bool()
            {
                return false;
            }
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
            }
            // A question of the window, such as the choice of folders, stands before it.
            let _ = SetForegroundWindow(GetLastActivePopup(window));
        }
        true
    }

    /// Whether this window has the person's attention, itself or through the page in it.
    pub fn in_front(window: isize) -> bool {
        // SAFETY: asks for one value and takes none.
        let front = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        front.0 as isize == window
    }

    /// Tells when the process that draws the page is gone (true), or a key got no answer from it (false).
    pub fn watch(view: &ICoreWebView2, tell: impl Fn(bool) + 'static) {
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(args) = args {
                // SAFETY: a live argument of this call, and a place for one value.
                unsafe { args.ProcessFailedKind(&mut kind)? };
            }
            match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => tell(true),
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => tell(false),
                _ => {}
            }
            Ok(())
        }));
        let mut token = 0;
        // SAFETY: a live web view on its own thread; it keeps the handler.
        let _ = unsafe { view.add_ProcessFailed(&handler, &mut token) };
    }

    /// The processes of the web view, and whether each one draws the page.
    fn processes(all: &ICoreWebView2Environment) -> Option<Vec<(u32, bool)>> {
        // Web views from before 2022 do not say which processes are theirs.
        let all: ICoreWebView2Environment8 = all.cast().ok()?;
        let (mut count, mut found) = (0, Vec::new());
        // SAFETY: live objects of the web view, asked on its own thread; each place holds one value.
        unsafe {
            let list = all.GetProcessInfos().ok()?;
            list.Count(&mut count).ok()?;
            for n in 0..count {
                let one = list.GetValueAtIndex(n).ok()?;
                let (mut id, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
                one.ProcessId(&mut id).ok()?;
                one.Kind(&mut kind).ok()?;
                found.push((
                    u32::try_from(id).ok()?,
                    kind == COREWEBVIEW2_PROCESS_KIND_RENDERER,
                ));
            }
        }
        found.iter().any(|(_, draws)| *draws).then_some(found)
    }

    fn opened(id: u32, right: u32) -> Option<OwnedHandle> {
        // SAFETY: no pointers; a handle that is not null is owned from here on.
        unsafe {
            let handle = OpenProcess(right, 0, id);
            (!handle.is_null()).then(|| OwnedHandle::from_raw_handle(handle))
        }
    }

    /// How long the drawing processes have worked, how much memory is theirs alone, and how much
    /// this program and the other processes of the web view have.
    pub fn used(all: &ICoreWebView2Environment) -> Option<(Duration, u64, u64)> {
        let (mut worked, mut memory, mut others) = (Duration::ZERO, 0, 0);
        let mut every = processes(all)?;
        every.push((std::process::id(), false));
        for (id, draws) in every {
            let process = match opened(id, PROCESS_QUERY_LIMITED_INFORMATION) {
                Some(process) => process,
                None if draws => return None,
                // One of the helpers has just ended.
                None => continue,
            };
            let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?;
            // SAFETY: an open process, and counters of the size that is told.
            let told = unsafe {
                K32GetProcessMemoryInfo(
                    process.as_raw_handle(),
                    (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                    size,
                )
            } != 0;
            let Some(time) = times(&process).filter(|_| told) else {
                if draws {
                    return None;
                }
                continue;
            };
            if !draws {
                others += counters.PrivateUsage as u64;
                continue;
            }
            worked += time;
            memory += counters.PrivateUsage as u64;
        }
        Some((worked, memory, others))
    }

    /// The processes that draw the page.
    pub fn ids(all: &ICoreWebView2Environment) -> Vec<u32> {
        let all = processes(all).unwrap_or_default();
        all.iter().filter(|one| one.1).map(|one| one.0).collect()
    }

    fn times(process: &OwnedHandle) -> Option<Duration> {
        let mut times = [FILETIME::default(); 4];
        let [made, ended, system, user] = &mut times;
        // SAFETY: an open process, and places for four times.
        if unsafe { GetProcessTimes(process.as_raw_handle(), made, ended, system, user) } == 0 {
            return None;
        }
        // In steps of a tenth of a millionth of a second.
        let steps = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some(
            times[2..]
                .iter()
                .map(|t| Duration::from_micros(steps(t) / 10))
                .sum(),
        )
    }

    /// How long a process has worked, asked from any thread.
    pub fn worked(id: u32) -> Option<Duration> {
        times(&opened(id, PROCESS_QUERY_LIMITED_INFORMATION)?)
    }

    /// Ends the drawing processes. The web view stays and can show a page again.
    pub fn end(all: &ICoreWebView2Environment) {
        for (id, draws) in processes(all).unwrap_or_default() {
            if let Some(process) = draws.then(|| opened(id, PROCESS_TERMINATE)).flatten() {
                // SAFETY: an open process of this program's own web view.
                unsafe { TerminateProcess(process.as_raw_handle(), 1) };
            }
        }
    }

    /// All memory of the computer.
    pub fn computer() -> Option<u64> {
        let mut all = MEMORYSTATUSEX {
            dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
            ..Default::default()
        };
        // SAFETY: a place of the size that is told.
        (unsafe { GlobalMemoryStatusEx(&mut all) } != 0).then_some(all.ullTotalPhys)
    }
}

/// Each creation takes the profile away from the others for a moment. One test, because the
/// waiting is remembered for the whole program.
#[test]
fn a_reader_starts_while_others_ask_for_its_profile() -> io::Result<()> {
    let over = AtomicBool::new(false);
    let start = || -> io::Result<()> {
        let null = || {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("NUL")
        };
        for _ in 0..60 {
            let mut command = Command::new(std::env::current_exe()?);
            // As jsr-sys gives them to a reader.
            for name in [
                "APPDATA",
                "LOCALAPPDATA",
                "SystemRoot",
                "TEMP",
                "TMP",
                "USERPROFILE",
            ] {
                command.env(name, std::env::var_os(name).unwrap_or_default());
            }
            let stdio = [null()?.into(), null()?.into(), null()?.into()];
            launch(command.args(["--list"]), stdio)?.kill()?;
        }
        Ok(())
    };
    std::thread::scope(|threads| {
        for _ in 0..2 {
            threads.spawn(|| {
                while !over.load(Relaxed) {
                    create_profile();
                }
            });
        }
        let readers = [(); 3].map(|()| threads.spawn(start));
        let ends = readers.map(|reader| reader.join());
        over.store(true, Relaxed);
        for end in ends {
            end.map_err(|_| io::Error::other("a thread ended"))??;
        }
        Ok::<_, io::Error>(())
    })?;
    a_missing_program_is_waited_for_once()?;
    start()
}

/// A program that cannot start costs its second once, not for every file.
#[cfg(test)]
fn a_missing_program_is_waited_for_once() -> io::Result<()> {
    let null = || {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("NUL")
    };
    let mut took = Vec::new();
    for _ in 0..3 {
        let mut command = Command::new(r"C:\Windows\no such reader.exe");
        command.env(
            "SystemRoot",
            std::env::var_os("SystemRoot").unwrap_or_default(),
        );
        let begun = std::time::Instant::now();
        assert!(
            launch(
                command.args(["helper"]),
                [null()?.into(), null()?.into(), null()?.into()]
            )
            .is_err()
        );
        took.push(begun.elapsed().as_millis());
    }
    assert!(took[1] < 500 && took[2] < 500, "{took:?}");
    Ok(())
}
