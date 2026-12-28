//! What the window has to know of the web view's own processes, and ending the one that draws.
#![allow(unsafe_code)]
use crate::native::time::times;
pub use crate::native::time::worked;
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    time::Duration,
};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, COREWEBVIEW2_PROCESS_KIND,
        COREWEBVIEW2_PROCESS_KIND_RENDERER, ICoreWebView2, ICoreWebView2Environment,
        ICoreWebView2Environment8,
    },
    ProcessFailedEventHandler,
};
use windows::core::Interface;
use windows_sys::Win32::System::{
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        TerminateProcess,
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

/// Ends the drawing processes. The web view stays and can show a page again.
pub fn end(all: &ICoreWebView2Environment) {
    for (id, draws) in processes(all).unwrap_or_default() {
        if let Some(process) = draws.then(|| opened(id, PROCESS_TERMINATE)).flatten() {
            // SAFETY: an open process of this program's own web view.
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        }
    }
}

/// Ends this process at once, without the farewell of the libraries in it.
pub fn end_self(code: u32) {
    // SAFETY: the number of the own process is always valid.
    unsafe { TerminateProcess(GetCurrentProcess(), code) };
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
