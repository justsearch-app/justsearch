//! Best-effort native diagnostics: a timestamp and one fixed event code only.
//! No document names, paths, queries, errors from external programs or settings
//! enter the log. It is neither required for startup nor used as application state.
use jsr_api::personal::window_log;
pub use jsr_api::personal::window_log::Event;
use serde_json::Value;
use std::{
    sync::{OnceLock, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

enum Message {
    Row(Event),
    End(mpsc::SyncSender<()>),
}
static OUT: OnceLock<mpsc::SyncSender<Message>> = OnceLock::new();
pub struct Finish;
pub fn start() -> Option<Finish> {
    let (send, recv) = mpsc::sync_channel::<Message>(32);
    thread::Builder::new()
        .name("letter-events".into())
        .spawn(move || {
            let mut last = None;
            while let Ok(message) = recv.recv() {
                let event = match message {
                    Message::Row(row) => row,
                    Message::End(done) => {
                        let _ = done.try_send(());
                        break;
                    }
                };
                let tick = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                // Repeated error reports cannot turn passive refresh into continuous disk writes.
                if matches!(event, Event::Lost | Event::Restored)
                    || last.is_none_or(|(code, at)| {
                        code != event.code() || tick.saturating_sub(at) >= 8
                    })
                {
                    let _ = window_log::append(tick, event);
                    last = Some((event.code(), tick));
                }
            }
        })
        .ok()?;
    OUT.set(send).ok()?;
    record(Event::Start);
    Some(Finish)
}
impl Drop for Finish {
    fn drop(&mut self) {
        let (done, seen) = mpsc::sync_channel(1);
        if OUT
            .get()
            .is_some_and(|out| out.try_send(Message::End(done)).is_ok())
        {
            let _ = seen.recv_timeout(Duration::from_millis(300));
        }
    }
}
pub fn record(event: Event) {
    if let Some(out) = OUT.get() {
        let _ = out.try_send(Message::Row(event));
    }
}
fn category(data: &Value) -> Option<Event> {
    let has_error = data["error"].is_string();
    match data["kind"].as_str()? {
        "session" if data["resumed"] == true => Some(Event::Restored),
        "blocked" => Some(Event::Profile),
        "problem" => Some(Event::Action),
        "applied" if has_error => Some(Event::Settings),
        "handoff" if has_error => Some(Event::Action),
        "searchError" => Some(Event::Search),
        "reading" if has_error => Some(Event::Read),
        "preview" if has_error => Some(Event::Preview),
        "modelError" => Some(Event::Download),
        "schedule" if has_error => Some(Event::Schedule),
        "state" if data["notice"].is_string() => Some(Event::Run),
        _ => None,
    }
}
pub fn observed(data: &Value) {
    if let Some(code) = category(data) {
        record(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn query_text_is_not_an_event() {
        let secret = "invented-secret-query file:///invented/Private.pdf";
        let data = json!({"kind":"problem","message":secret,"question":secret,"path":secret});
        assert_eq!(category(&data).map(Event::code), Some("action-refused"));
        assert!(category(&json!({"kind":"answer","question":secret})).is_none());
    }
}
