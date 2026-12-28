//! The native shell only. The caller owns all state, actions and asset contents.
mod clipboard;
mod leaving;
mod net;
mod original;
#[cfg(target_os = "linux")]
mod painting;
mod recovery;
mod said;
pub use clipboard::Copied;
pub use original::{Original, show_folder, show_page};
use said::said;
pub use said::speak;
use std::{
    borrow::Cow,
    error::Error,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder},
};
use wry::{WebContext, WebViewBuilder, http};

/// The only URI the main frame is allowed to visit. Windows maps the private
/// scheme to a WebView2 resource filter, not an HTTP server.
const START: &str = "letter://localhost/";
#[cfg(windows)]
const ORIGIN: &str = "https://letter.localhost/";
#[cfg(not(windows))]
const ORIGIN: &str = START;

pub type Failure = Box<dyn Error>;
pub type Asset = (&'static str, &'static [u8]);

/// What the owner of the profile's run folder does so that one window is open for it.
pub struct Single {
    /// The window stands, on Windows with its number. Elsewhere: the file to watch for a call.
    pub stands: Box<dyn Fn(Option<isize>) -> Option<PathBuf>>,
    /// A second start's call, answered by asking: the launcher's leave to take the front.
    pub call: Box<dyn Fn() -> Option<String>>,
}

/// Brings the window of another start of this program forward, where one process can do that.
pub fn come_forward(window: isize, process: u32) -> bool {
    #[cfg(windows)]
    return jsr_confine::page::come_forward(window, process);
    #[cfg(not(windows))]
    {
        let _ = (window, process);
        false
    }
}

pub enum Input {
    Message(String),
    Folders(u32, Vec<PathBuf>),
    /// The folder a new one is to be made in; none when the person thought better of it.
    Placed(u32, Option<PathBuf>),
    Dropped(Vec<PathBuf>),
    /// The page is gone. `ended`: it was ended here, because it did not answer or grew too large.
    ViewLost {
        ended: bool,
    },
    /// `person`: they closed it, and it isn't ending because the page is lost for good.
    Closing {
        person: bool,
    },
}

enum Notice {
    Message(String),
    Pick(u32),
    Place(u32),
    Lost,
    /// The page is to come again, in another language.
    Anew,
    /// Whether something is being drawn that the page has not said to stand yet.
    Drawing(bool),
    /// A key or a click got no answer from the page.
    Silent,
    Ready,
    /// The person closes the window by a key, as with its own button.
    Leave,
    /// The system ends this program, as when its package changes or the session goes down.
    #[cfg(target_os = "linux")]
    Ended,
    WholeScreen,
    /// To the clipboard, and who is told whether it got there.
    Copy(Copied, Box<dyn FnOnce(bool) + Send>),
    /// What the closed window still has to say, before the program ends.
    LastWord(&'static str),
    Exit,
}

/// User-configured native known folders. The caller validates current existence,
/// membership and exclusions and decides whether to issue an opaque choice.
pub fn suggested_folders() -> Vec<(&'static str, PathBuf)> {
    [
        ("Documents", dirs::document_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Downloads", dirs::download_dir()),
        ("Home", dirs::home_dir()),
    ]
    .into_iter()
    .filter_map(|(name, p)| Some((name, p?)))
    .collect()
}

/// Where Thunderbird keeps its mail, of the usual places, those that exist and lie in no chosen
/// folder: `~/.thunderbird`, its snap and flatpak homes, and `%APPDATA%\Thunderbird\Profiles`.
/// Only whether a folder exists is looked at; nothing in it is read, and nothing is chosen.
pub fn thunderbird_folders(chosen: &[PathBuf]) -> Vec<PathBuf> {
    crate::thunderbird_folders_in(
        dirs::home_dir().as_deref(),
        dirs::config_dir().as_deref().filter(|_| cfg!(windows)),
        chosen,
    )
}

/// A capability to deliver already encoded data to the app view or ask the
/// window thread to present the native dialog. It cannot navigate or load files.
#[derive(Clone)]
pub struct Port(EventLoopProxy<Notice>, Page);
/// The processes that draw the page now, known once it has begun.
type Page = Arc<Mutex<Vec<u32>>>;

impl Port {
    /// How long the page has worked since it began, where the system tells it.
    pub fn worked(&self) -> Option<Duration> {
        let page = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let each = page.iter().map(|id| recovery::worked(*id));
        (!page.is_empty()).then(|| each.sum()).flatten()
    }

    /// Argument is a JSON *string* literal, encoded by the trusted Rust caller.
    pub fn deliver(&self, encoded: String) {
        let _ = self.0.send_event(Notice::Message(encoded));
    }

    pub fn pick(&self, request: u32) {
        let _ = self.0.send_event(Notice::Pick(request));
    }

    /// Asks the person for one folder, to make a new one in.
    pub fn place(&self, request: u32) {
        let _ = self.0.send_event(Notice::Place(request));
    }

    pub fn ready(&self) {
        let _ = self.0.send_event(Notice::Ready);
    }

    /// Load the page again, with the files `assets` gives by now.
    pub fn anew(&self) {
        let _ = self.0.send_event(Notice::Anew);
    }

    /// Something is drawn, or all of it stands: only meanwhile the page is watched.
    pub fn drawing(&self, drawing: bool) {
        let _ = self.0.send_event(Notice::Drawing(drawing));
    }

    pub fn leave(&self) {
        let _ = self.0.send_event(Notice::Leave);
    }

    /// The window over the whole screen, or back as it was.
    pub fn whole_screen(&self) {
        let _ = self.0.send_event(Notice::WholeScreen);
    }

    /// What the person copied, for other programs. `told` hears whether the system took it.
    pub fn copy(&self, copied: Copied, told: impl FnOnce(bool) + Send + 'static) {
        let _ = self.0.send_event(Notice::Copy(copied, Box::new(told)));
    }

    pub fn last_word(&self, message: &'static str) {
        let _ = self.0.send_event(Notice::LastWord(message));
    }

    pub fn close(&self) {
        let _ = self.0.send_event(Notice::Exit);
    }
}

fn asset_response(
    request: http::Request<Vec<u8>>,
    assets: fn(&str) -> Option<Asset>,
) -> http::Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    let mut response = http::Response::new(Cow::Borrowed(&[] as &[u8]));
    if request.method() == http::Method::GET
        && request.uri().host() == Some("localhost")
        && request.uri().query().is_none()
        && let Some((kind, data)) = assets(path)
    {
        let headers = response.headers_mut();
        headers.insert(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static(kind),
        );
        headers.insert(
            http::header::CACHE_CONTROL,
            http::HeaderValue::from_static("no-store"),
        );
        headers.insert(
            http::header::X_CONTENT_TYPE_OPTIONS,
            http::HeaderValue::from_static("nosniff"),
        );
        headers.insert(http::header::CONTENT_SECURITY_POLICY, http::HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'none'; frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
        ));
        *response.body_mut() = Cow::Borrowed(data);
    } else {
        *response.status_mut() = http::StatusCode::NOT_FOUND;
    }
    response
}

pub fn failure(message: &str) {
    eprintln!("{message}");
    dialog(message, false);
}

/// One message of its own, for work that goes on after the window has closed.
pub fn tell(message: &str, well: bool) {
    if well {
        dialog(message, true);
    } else {
        failure(message);
    }
}

fn dialog(message: &str, well: bool) {
    #[cfg(target_os = "linux")]
    if gtk::init().is_ok() {
        use gtk::prelude::*;
        let dialog = gtk::MessageDialog::new(
            None::<&gtk::Window>,
            gtk::DialogFlags::MODAL,
            if well {
                gtk::MessageType::Info
            } else {
                gtk::MessageType::Error
            },
            gtk::ButtonsType::Close,
            message,
        );
        dialog.set_title("JustSearch");
        dialog.run();
        dialog.close();
    }
    #[cfg(windows)]
    rfd::MessageDialog::new()
        .set_title("JustSearch")
        .set_level(if well {
            rfd::MessageLevel::Info
        } else {
            rfd::MessageLevel::Error
        })
        .set_description(message)
        .show();
}

/// Enter the portable development profile *before* opening any JustSearch
/// places or starting a webview. No global process environment mutation.
pub fn profile(root: &Path) -> io::Result<Option<i32>> {
    if !root.is_absolute() {
        return Err(io::Error::other(
            "Choose an absolute path for the portable profile.",
        ));
    }
    let mut entries = Vec::<(&str, OsString)>::new();
    for (name, path) in crate::environment(root) {
        for at in [root, &path] {
            match std::fs::symlink_metadata(at) {
                Ok(m) if m.is_dir() && !linked(&m) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                _ => {
                    return Err(io::Error::other(
                        "The portable profile needs a regular writable folder, not a link.",
                    ));
                }
            }
        }
        entries.push((name, path.into_os_string()));
    }
    if entries
        .iter()
        .all(|(name, value)| std::env::var_os(name).as_deref() == Some(OsStr::new(value)))
    {
        return Ok(None);
    }
    let mut command = Command::new(std::env::current_exe()?);
    command.args(std::env::args_os().skip(1)).envs(entries);
    let status = crate::no_window(&mut command).status()?;
    Ok(Some(status.code().unwrap_or(1)))
}

pub use crate::linked;

/// Settle how WebKit paints, in the environment of a new start before GTK can start any threads;
/// do not mutate a running process environment.
pub fn renderer() -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let is = |name, value: &str| std::env::var_os(name).as_deref() == Some(OsStr::new(value));
        let nvidia = Path::new("/sys/module/nvidia/version").is_file()
            || is("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
            || is("GBM_BACKEND", "nvidia-drm");
        let card = painting::card(Path::new("/dev/dri"));
        let switches = painting::switches(nvidia, card, |name| std::env::var_os(name).is_some());
        if !switches.is_empty() {
            use std::os::unix::process::CommandExt;
            return Err(Command::new(std::env::current_exe()?)
                .args(std::env::args_os().skip(1))
                .envs(switches.into_iter().map(|name| (name, "1")))
                .exec());
        }
    }
    Ok(())
}

/// Gives the memory of a large file back once it is closed, for as long as the window is open.
/// Only glibc has to be told. Without it the window still works, it only grows.
pub fn return_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    jsr_confine::memory::return_large_blocks();
}

/// The window builder with the program's icon for title bar and taskbar; an installer puts the
/// file beside the programs. Linux takes the icon from the menu entry.
fn named() -> WindowBuilder {
    #[cfg(windows)]
    {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        let icon = |side| {
            let file = std::env::current_exe()
                .ok()?
                .with_file_name("justsearch.ico");
            let size = tao::dpi::PhysicalSize::new(side, side);
            tao::window::Icon::from_path(file, Some(size)).ok()
        };
        WindowBuilder::new()
            .with_window_icon(icon(32))
            .with_taskbar_icon(icon(48))
    }
    #[cfg(not(windows))]
    WindowBuilder::new()
}

/// Runs the window to its end, and the program with it.
fn go(
    events: EventLoop<Notice>,
    turn: impl FnMut(Event<'_, Notice>, &EventLoopWindowTarget<Notice>, &mut ControlFlow) + 'static,
) -> ! {
    // The web view is let go here, and then Windows is not asked to take leave of every library:
    // all work has ended by now, and a library that waits there for one of its threads, which are
    // gone already, would keep the program without a window for good.
    #[cfg(windows)]
    {
        use tao::platform::run_return::EventLoopExtRunReturn;
        let mut events = events;
        let code = events.run_return(turn);
        leaving::end(code)
    }
    #[cfg(not(windows))]
    events.run(turn)
}

/// Run a single native window with a private, non-navigable asset surface.
pub fn run<F>(
    profile: &Path,
    assets: fn(&str) -> Option<Asset>,
    single: Single,
    start: impl FnOnce(Port) -> Result<F, Failure>,
) -> Result<(), Failure>
where
    F: Fn(Input) + 'static,
{
    let events = EventLoopBuilder::<Notice>::with_user_event().build();
    let monitor = events
        .primary_monitor()
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()));
    let size = monitor.map_or(LogicalSize::new(1080., 780.), |m| {
        LogicalSize::new(
            (m.width - 64.).clamp(420., 1120.),
            (m.height - 114.).clamp(360., 830.),
        )
    });
    let window = named()
        .with_title("JustSearch")
        .with_maximized(
            cfg!(windows) && monitor.is_some_and(|m| m.height < 870. || m.width < 1050.),
        )
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(400., 350.))
        .build(&events)?;
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        (single.stands)(Some(window.hwnd()));
    }
    let single = std::rc::Rc::new(single);
    let leaves = std::rc::Rc::new(std::cell::Cell::new(false));
    #[cfg(target_os = "linux")]
    let calls = (single.stands)(None).and_then(|call| {
        use gtk::{gio, prelude::*};
        use tao::platform::unix::WindowExtUnix;
        let watch = gio::File::for_path(call)
            .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            .ok()?;
        // Answered here and not by the events below: they wait while the folder chooser or another
        // dialog stands.
        let (window, single, leaves) =
            (window.gtk_window().clone(), single.clone(), leaves.clone());
        let answer = move || {
            // While it closes the start waits, and opens a window of its own afterwards.
            if !leaves.get()
                && let Some(leave) = (single.call)()
            {
                window.deiconify();
                if !leave.is_empty() {
                    window.set_startup_id(&leave);
                }
                window.present();
            }
        };
        // One that came before the watch began is met too.
        answer();
        watch.connect_changed(move |_, _, _, _| answer());
        Some(watch)
    });
    let page = Page::default();
    let port = Port(events.create_proxy(), page.clone());
    let handler = std::rc::Rc::new(start(port)?);
    let input = handler.clone();
    let drop_input = handler.clone();
    let mut context = WebContext::new(Some(profile.join("cache").join("view")));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(true)
        .with_devtools(false)
        .with_autoplay(false)
        .with_clipboard(false)
        .with_general_autofill_enabled(false)
        .with_hotkeys_zoom(false)
        .with_initialization_script(
            "Object.defineProperty(window,'letterNativeBoot',{value:true});",
        )
        .with_back_forward_navigation_gestures(false)
        .with_custom_protocol("letter".into(), move |_, request| {
            asset_response(request, assets)
        })
        .with_navigation_handler(|url| url == ORIGIN)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_ipc_handler(move |request| {
            if request.uri() == ORIGIN && request.body().len() <= 65536 {
                input(Input::Message(request.into_body()));
            }
        })
        .with_drag_drop_handler(move |event| {
            if let wry::DragDropEvent::Drop { paths, .. } = event {
                drop_input(Input::Dropped(paths));
            }
            // Consume the native drop; never navigate to its file or expose its path to a page.
            true
        })
        .with_url(START);
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("No native view container.")?)?
    };
    #[cfg(windows)]
    let view = {
        use wry::WebViewBuilderExtWindows;
        builder
            .with_https_scheme(true)
            .with_default_context_menus(false)
            .with_browser_accelerator_keys(false)
            .with_browser_extensions_enabled(false)
            .with_additional_browser_args(
                "--disable-background-networking --disable-sync --no-first-run",
            )
            .build(&window)?
    };

    recovery::watch(&view, events.create_proxy());
    // Without this what was changed in the last moments would be lost with the process.
    #[cfg(target_os = "linux")]
    for signal in [nix::libc::SIGTERM, nix::libc::SIGHUP] {
        let ending = events.create_proxy();
        gtk::glib::unix_signal_add_local(signal, move || {
            let _ = ending.send_event(Notice::Ended);
            gtk::glib::ControlFlow::Continue
        });
    }
    let mut recovery = recovery::Recovery::default();
    let mut net = net::Net::default();
    let most = net::most(recovery::computer());
    // Set by the page's answer; a new one for every page and every question.
    let mut answer = Arc::new(AtomicBool::new(false));
    let mut ended = false;
    let mut closing = None;
    let reading = leaving::Reading::default();
    let close = {
        let (handler, reading) = (handler.clone(), reading.clone());
        move |window: &Window, person: bool| {
            let until = Instant::now() + Duration::from_secs(8);
            leaving::watch(leaving::STEPS, &reading);
            window.set_visible(false);
            leaves.set(true);
            handler(Input::Closing { person });
            Some(until)
        }
    };
    go(events, move |event, _, control| {
        let _context = &context;
        #[cfg(target_os = "linux")]
        let _calls = &calls;
        // It holds the lock to the end: only then may another window open.
        let _single = &single;
        *control = ControlFlow::Wait;
        match event {
            Event::UserEvent(Notice::Lost) if closing.is_none() => {
                net.fresh();
                handler(Input::ViewLost {
                    ended: std::mem::take(&mut ended),
                });
                if recovery.lost(Instant::now()) || recovery.offer(&window) {
                    recovery.reload(&view);
                } else {
                    closing = close(&window, false);
                }
            }
            #[cfg(target_os = "linux")]
            Event::UserEvent(Notice::Ended) if closing.is_none() => {
                closing = close(&window, false);
            }
            Event::UserEvent(Notice::Anew) if closing.is_none() => {
                net.fresh();
                recovery.reload(&view);
            }
            Event::UserEvent(Notice::Ready) => {
                // On Windows a page that came again has no keyboard until somebody clicks into it.
                if recovery.deadline.take().is_some() && recovery::in_front(&window) {
                    let _ = view.focus();
                }
                *page.lock().unwrap_or_else(|e| e.into_inner()) = recovery::processes(&view);
            }
            Event::UserEvent(Notice::Drawing(drawing)) => net.drawing(Instant::now(), drawing),
            Event::UserEvent(Notice::Silent) => net.silent(Instant::now()),
            Event::UserEvent(Notice::Message(encoded)) if closing.is_none() => {
                let script = format!("window.letter?.(JSON.parse({encoded}))");
                if view.evaluate_script(&script).is_err() {
                    eprintln!("JustSearch could not update the window.");
                }
            }
            Event::UserEvent(Notice::Pick(id)) if closing.is_none() => {
                #[cfg(target_os = "linux")]
                let selected = {
                    use gtk::prelude::*;
                    use tao::platform::unix::WindowExtUnix;
                    // Reuse the GTK thread that owns the window and its main
                    // context. A second GTK loop cannot service this modal.
                    let dialog = gtk::FileChooserNative::new(
                        Some(&said("Choose folders to search")),
                        Some(window.gtk_window()),
                        gtk::FileChooserAction::SelectFolder,
                        Some(&said("Choose")),
                        Some(&said("Cancel")),
                    );
                    dialog.set_select_multiple(true);
                    dialog.set_create_folders(false);
                    dialog.set_local_only(true);
                    dialog.set_modal(true);
                    if dialog.run() == gtk::ResponseType::Accept {
                        dialog.filenames()
                    } else {
                        Vec::new()
                    }
                };
                #[cfg(windows)]
                let selected = rfd::FileDialog::new()
                    .set_title(said("Choose folders to search"))
                    .set_parent(&window)
                    .set_can_create_directories(false)
                    .pick_folders()
                    .unwrap_or_default();
                let _ = view.focus();
                handler(Input::Folders(id, selected));
            }
            Event::UserEvent(Notice::Place(id)) if closing.is_none() => {
                #[cfg(target_os = "linux")]
                let chosen = {
                    use gtk::prelude::*;
                    use tao::platform::unix::WindowExtUnix;
                    let dialog = gtk::FileChooserNative::new(
                        Some(&said("Where to save the folder")),
                        Some(window.gtk_window()),
                        gtk::FileChooserAction::SelectFolder,
                        Some(&said("Save here")),
                        Some(&said("Cancel")),
                    );
                    dialog.set_create_folders(true);
                    dialog.set_local_only(true);
                    dialog.set_modal(true);
                    (dialog.run() == gtk::ResponseType::Accept)
                        .then(|| dialog.filename())
                        .flatten()
                };
                #[cfg(windows)]
                let chosen = rfd::FileDialog::new()
                    .set_title(said("Where to save the folder"))
                    .set_parent(&window)
                    .set_can_create_directories(true)
                    .pick_folder();
                let _ = view.focus();
                handler(Input::Placed(id, chosen));
            }
            Event::UserEvent(Notice::WholeScreen) if closing.is_none() => {
                let on = window.fullscreen().is_none();
                window.set_fullscreen(on.then_some(tao::window::Fullscreen::Borderless(None)));
            }
            Event::UserEvent(Notice::Copy(copied, told)) if closing.is_none() => {
                told(copied.set().is_ok());
            }
            Event::UserEvent(Notice::Leave)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } if closing.is_none() => {
                closing = close(&window, true);
            }
            // It stays until it is read. Then the program ends, whatever it still waited for.
            Event::UserEvent(Notice::LastWord(message)) if closing.is_some() => {
                reading.during(|| failure(&said(message)))
            }
            Event::UserEvent(Notice::Exit) => {
                *control = ControlFlow::Exit;
                return;
            }
            _ => {}
        }
        if closing.is_none()
            && recovery.deadline.is_none()
            && let Some(next) = net.next
        {
            let now = Instant::now();
            if now >= next {
                let used = recovery::used(&view);
                match net.look(now, answer.load(Ordering::Relaxed), used, most) {
                    net::Step::Wait => {}
                    net::Step::Ask => {
                        answer = Arc::default();
                        let sign = answer.clone();
                        let _ = view.evaluate_script_with_callback("1", move |_| {
                            sign.store(true, Ordering::Relaxed);
                        });
                    }
                    net::Step::End => {
                        ended = true;
                        net.fresh();
                        recovery::end(&view);
                    }
                }
            }
            if let Some(next) = net.next {
                *control = ControlFlow::WaitUntil(next);
            }
        }
        if closing.is_none()
            && let Some(deadline) = recovery.deadline
        {
            if Instant::now() < deadline {
                *control = ControlFlow::WaitUntil(deadline);
            } else if recovery.offer(&window) {
                recovery.reload(&view);
                if let Some(next) = recovery.deadline {
                    *control = ControlFlow::WaitUntil(next);
                }
            } else {
                closing = close(&window, false);
            }
        }
        if let Some(deadline) = closing {
            *control = if Instant::now() >= deadline {
                ControlFlow::ExitWithCode(1)
            } else {
                ControlFlow::WaitUntil(deadline)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    /// With its `x11` part the window's library keeps a connection of its own to the display. It
    /// asks for every key pressed in any program, and crashes when the display goes away.
    #[test]
    fn the_window_never_listens_to_the_keys_of_other_programs() {
        let lock = include_str!("../../../Cargo.lock");
        assert!(lock.contains("name = \"tao\""));
        assert!(!lock.contains("name = \"x11-dl\""));
    }
}
