//! Loss of the web process is not a window close. Retry the one private app
//! URL, never a previous navigation or input action; keep a native way out.
use super::{Notice, net::Used};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use tao::{event_loop::EventLoopProxy, window::Window};
#[cfg(target_os = "linux")]
use webkit2gtk::WebViewExt;
#[cfg(target_os = "linux")]
use wry::WebViewExtUnix;
#[cfg(windows)]
use wry::WebViewExtWindows;

#[cfg(target_os = "linux")]
pub(super) use super::net::computer;
#[cfg(windows)]
pub(super) use jsr_confine::page::computer;

#[cfg(target_os = "linux")]
pub(super) fn watch(view: &wry::WebView, events: EventLoopProxy<Notice>) {
    let lost = events.clone();
    view.webview().connect_web_process_terminated(move |_, _| {
        let _ = lost.send_event(Notice::Lost);
    });
    view.webview()
        .connect_is_web_process_responsive_notify(move |view| {
            if !view.is_web_process_responsive() {
                let _ = events.send_event(Notice::Silent);
            }
        });
}
#[cfg(windows)]
pub(super) fn watch(view: &wry::WebView, events: EventLoopProxy<Notice>) {
    jsr_confine::page::watch(&view.webview(), move |gone| {
        let _ = events.send_event(if gone { Notice::Lost } else { Notice::Silent });
    });
}

/// What the page has used so far, where the system tells it.
#[cfg(target_os = "linux")]
pub(super) fn used(_: &wry::WebView) -> Option<Used> {
    super::net::used()
}
#[cfg(windows)]
pub(super) fn used(view: &wry::WebView) -> Option<Used> {
    let (worked, memory, own) = jsr_confine::page::used(&view.environment())?;
    Some(Used {
        worked,
        memory,
        own,
    })
}

/// The processes that draw the page.
#[cfg(target_os = "linux")]
pub(super) fn processes(_: &wry::WebView) -> Vec<u32> {
    super::net::pages()
        .into_iter()
        .map(|(pid, _)| pid)
        .collect()
}
#[cfg(windows)]
pub(super) fn processes(view: &wry::WebView) -> Vec<u32> {
    jsr_confine::page::ids(&view.environment())
}
#[cfg(target_os = "linux")]
pub(super) use super::net::worked;
#[cfg(windows)]
pub(super) use jsr_confine::page::worked;

/// Ends the page, whatever it is doing. That it is gone is told as after a crash.
#[cfg(target_os = "linux")]
pub(super) fn end(view: &wry::WebView) {
    view.webview().terminate_web_process();
}
#[cfg(windows)]
pub(super) fn end(view: &wry::WebView) {
    jsr_confine::page::end(&view.environment());
}

/// Whether the page that came again is to be given the keyboard: elsewhere it keeps it by itself.
#[cfg(target_os = "linux")]
pub(super) fn in_front(_: &Window) -> bool {
    false
}
#[cfg(windows)]
pub(super) fn in_front(window: &Window) -> bool {
    use tao::platform::windows::WindowExtWindows;
    jsr_confine::page::in_front(window.hwnd())
}

const AGAIN: Duration = Duration::from_secs(60);
const LOAD: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(super) struct Recovery {
    losses: VecDeque<Instant>,
    pub(super) deadline: Option<Instant>,
}
impl Recovery {
    pub(super) fn lost(&mut self, now: Instant) -> bool {
        while self
            .losses
            .front()
            .is_some_and(|time| now.duration_since(*time) >= AGAIN)
        {
            self.losses.pop_front();
        }
        self.losses.push_back(now);
        self.losses.len() <= 2
    }
    pub(super) fn reload(&mut self, view: &wry::WebView) {
        self.deadline = Some(Instant::now() + LOAD);
        if view.load_url(super::ORIGIN).is_err() {
            eprintln!("JustSearch could not open its window again.");
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn offer(&mut self, window: &Window) -> bool {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        self.deadline = None;
        let dialog = gtk::MessageDialog::new(
            Some(window.gtk_window()),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Warning,
            gtk::ButtonsType::None,
            &super::said("The JustSearch window stopped responding."),
        );
        dialog.set_title("JustSearch");
        dialog.set_secondary_text(Some(&super::said("Your folders and saved index have not been reset. Try opening the window again, or close JustSearch.")));
        dialog.add_button(&super::said("Close JustSearch"), gtk::ResponseType::Close);
        dialog.add_button(&super::said("Try again"), gtk::ResponseType::Accept);
        dialog.set_default_response(gtk::ResponseType::Accept);
        let retry = dialog.run() == gtk::ResponseType::Accept;
        dialog.close();
        if retry {
            self.losses.clear();
        }
        retry
    }
    #[cfg(windows)]
    pub(super) fn offer(&mut self, window: &Window) -> bool {
        self.deadline = None;
        let retry = rfd::MessageDialog::new()
            .set_title("JustSearch")
            .set_parent(window)
            .set_level(rfd::MessageLevel::Warning)
            .set_buttons(rfd::MessageButtons::YesNo)
            .set_description(super::said("The JustSearch window stopped responding. Your folders and saved index have not been reset.\n\nOpen the window again?"))
            .show()
            == rfd::MessageDialogResult::Yes;
        if retry {
            self.losses.clear();
        }
        retry
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_two_unprompted_reloads_per_minute() {
        let mut r = Recovery::default();
        let start = Instant::now();
        assert!(r.lost(start));
        assert!(r.lost(start + Duration::from_secs(2)));
        assert!(!r.lost(start + Duration::from_secs(3)));
        assert!(r.lost(start + Duration::from_secs(63)));
    }
}
