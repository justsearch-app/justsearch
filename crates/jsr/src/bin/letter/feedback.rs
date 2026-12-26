//! What a person writes to the makers of JustSearch. Sent only when they press Send, and only
//! what the page names: their text, their email address if given, the build and the system.
//! No file name, search, count or setting goes along. The system's curl carries it, as it
//! carries downloads, so nothing here opens a connection by itself.
use crate::{
    errand::Errand,
    support::{SYSTEM, build},
};
use jsr_settings::feedback::{self, Draft, Sent};
use jsr_sys::{Places, window::Port};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    hash::{BuildHasher, RandomState},
    io::Write,
    process::{Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
};

const ADDRESS: &str = "https://feedback.eliasjustus.workers.dev/messages";
const LONGEST: usize = 10_000;

const NOT_SENT: &str = "Not sent. Check your internet connection and try again.";
const TOO_MANY: &str = "Not sent. The inbox takes no more messages today. Try again tomorrow.";
const REFUSED: &str = "Not sent. The inbox did not accept this message.";
const STILL_BUSY: &str = "Not sent. The message before it is still on its way. Try again shortly.";
const NO_CURL: &str = "Not sent. JustSearch needs the program curl for this.";

/// Only a build for trying things out can write to an inbox on this computer.
fn address() -> (String, &'static str) {
    #[cfg(debug_assertions)]
    if let Ok(local) = std::env::var("JUSTSEARCH_FEEDBACK_ADDRESS")
        && local.starts_with("http://127.0.0.1:")
    {
        return (local, "=http");
    }
    (ADDRESS.into(), "=https")
}

/// The numbers of the messages whose matter this version finished, one a line.
const DONE: &str = include_str!("feedback-done.txt");

fn finished(list: &str) -> Vec<&str> {
    let lines = list.lines().map(str::trim);
    lines
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn list() -> String {
    #[cfg(debug_assertions)]
    if let Ok(own) = std::env::var("JUSTSEARCH_FEEDBACK_DONE") {
        return own;
    }
    DONE.into()
}

#[derive(Default)]
pub struct Letterbox {
    errand: Errand,
    done: Vec<Sent>,
    /// What this window saved or found last of what isn't sent.
    draft: Arc<Mutex<Option<Draft>>>,
}

impl Letterbox {
    /// What is done is compared once: a running program finishes nothing new.
    pub fn open() -> Self {
        let done = Places::find()
            .and_then(|p| feedback::done(&p, &finished(&list())))
            .unwrap_or_default();
        let draft = Places::find().and_then(|p| feedback::draft(&p));
        Self {
            done,
            draft: Arc::new(Mutex::new(draft.unwrap_or_default())),
            ..Self::default()
        }
    }

    /// For a page that has just begun: what was written before it and not sent.
    pub fn unsent(&self) -> Option<Value> {
        let draft = self.draft.lock().unwrap_or_else(|e| e.into_inner());
        let Draft { text, email, asked } = draft.as_ref()?;
        Some(json!({"kind":"feedbackDraft","text":text,"email":email,"asked":asked}))
    }

    /// It stays on this computer: nothing of it goes anywhere before Send.
    pub fn keep(&self, now: Draft) {
        // What can't be saved is still in the window, and the next letter tries again.
        let _ = Places::find().and_then(|p| keep(&p, &self.draft, now));
    }

    pub fn state(&self) -> Value {
        let done: Vec<_> = self.done.iter().map(|s| json!([s.id, s.text])).collect();
        json!({"system":SYSTEM,"done":done})
    }

    pub fn seen(&mut self, ids: &[String]) {
        self.done.retain(|s| !ids.contains(&s.id));
        // Not written down it is said once more after the next start, which harms nothing.
        let _ = Places::find().and_then(|p| feedback::seen(&p, ids));
    }

    pub fn send(&self, port: &Port, press: u32, text: &str, email: &str) {
        let message = message(text, email);
        let draft = self.draft.clone();
        let work = move || {
            let (address, protocol) = address();
            deliver(&address, protocol, &message)?;
            // It arrived. That nothing can be said about it later is no failure.
            let _ = Places::find().and_then(|p| arrived(&p, &draft, &message));
            Ok(json!({}))
        };
        self.errand.run(port, ("feedback", press), STILL_BUSY, work);
    }
}

fn keep(places: &Places, held: &Mutex<Option<Draft>>, now: Draft) -> std::io::Result<()> {
    let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
    feedback::keep_draft(places, held.as_ref(), &now)?;
    *held = (!now.text.trim().is_empty()).then_some(now);
    Ok(())
}

/// The inbox has it. It is no draft any more, even if the window closes before it hears of
/// it; what was written since then stays one.
fn arrived(places: &Places, held: &Mutex<Option<Draft>>, message: &Value) -> std::io::Result<()> {
    let part = |name: &str| message[name].as_str().unwrap_or_default();
    let sent = |d: &Draft| d.text == part("text") && d.email.trim() == part("email");
    let same = held.lock().is_ok_and(|d| d.as_ref().is_some_and(sent));
    if same && !jsr_engine::plant("feedback-draft-outlives-send") {
        keep(places, held, Draft::default())?;
    }
    feedback::remember(places, part("id"), part("text"))
}

fn message(text: &str, email: &str) -> Value {
    json!({
        "id": id(text, email),
        "project": "justsearch",
        "version": build(),
        "system": SYSTEM,
        "text": text,
        "email": email.trim(),
    })
}

/// The same text sent again from this window has the same id, so the inbox keeps it once even
/// when only its answer was lost. Chance from this run keeps two people's equal texts apart.
fn id(text: &str, email: &str) -> String {
    static RUN: OnceLock<[u64; 2]> = OnceLock::new();
    let run = RUN.get_or_init(|| [0, 1].map(|n| RandomState::new().hash_one(n)));
    let digest = Sha256::digest(json!([run, text, email.trim()]).to_string());
    jsr_engine::hex(&digest[..16])
}

fn deliver(address: &str, protocol: &str, message: &Value) -> Result<(), &'static str> {
    let text = message["text"].as_str().unwrap_or_default();
    if address.is_empty() || text.trim().is_empty() || text.encode_utf16().count() > LONGEST {
        return Err(REFUSED);
    }
    let curl = jsr_api::personal::curl().ok_or(NO_CURL)?;
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut child = jsr_sys::no_window(&mut Command::new(curl))
        .args(["-q", "--silent", "--globoff", "--proto", protocol])
        .args(["--connect-timeout", "10", "--max-time", "30"])
        .args(["--user-agent", "JustSearch", "--header"])
        .args(["Content-Type: application/json", "--data-binary", "@-"])
        .args(["--output", nowhere, "--write-out", "%{response_code}"])
        .arg(address)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NO_CURL)?;
    // A curl that ended early closes its end; its own result says why.
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(message.to_string().as_bytes());
    }
    let answer = child.wait_with_output().map_err(|_| NOT_SENT)?;
    match (answer.status.success(), answer.stdout.as_slice()) {
        (true, b"200") => Ok(()),
        (true, b"429") => Err(TOO_MANY),
        (true, b"400") => Err(REFUSED),
        _ => Err(NOT_SENT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read},
        net::TcpListener,
        thread,
    };

    fn inbox(status: &'static str) -> (String, thread::JoinHandle<(String, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/messages", listener.local_addr().unwrap());
        let served = thread::spawn(move || {
            let mut stream = BufReader::new(listener.accept().unwrap().0);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                    length = n.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let answer =
                format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            stream.get_mut().write_all(answer.as_bytes()).unwrap();
            (head, String::from_utf8(body).unwrap())
        });
        (address, served)
    }

    #[test]
    fn a_message_arrives_as_written_and_names_nothing_else() {
        let (address, served) = inbox("200 OK");
        let text = "@/etc/passwd\n\"Grüße\" 👋 %{url} \\";
        let sent = message(text, " a@b.example ");
        assert_eq!(deliver(&address, "=http", &sent), Ok(()));
        let (head, body) = served.join().unwrap();
        assert!(head.starts_with("POST /messages "));
        assert!(!head.contains("Expect"));
        let got: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(got["text"], text);
        assert_eq!(got["email"], "a@b.example");
        let mut names: Vec<_> = got.as_object().unwrap().keys().collect();
        names.sort();
        assert_eq!(
            names,
            ["email", "id", "project", "system", "text", "version"]
        );
    }

    #[test]
    fn only_the_inbox_saying_so_counts_as_sent() {
        for (status, said) in [
            ("429 Too Many Requests", TOO_MANY),
            ("400 Bad Request", REFUSED),
            ("503 Service Unavailable", NOT_SENT),
            ("302 Found", NOT_SENT),
            ("204 No Content", NOT_SENT),
        ] {
            let (address, served) = inbox(status);
            assert_eq!(deliver(&address, "=http", &message("x", "")), Err(said));
            served.join().unwrap();
        }
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let address = format!("http://{closed}/messages");
        assert_eq!(deliver(&address, "=http", &message("x", "")), Err(NOT_SENT));
        // The way real messages go refuses an unprotected connection.
        assert_eq!(
            deliver(&address, "=https", &message("x", "")),
            Err(NOT_SENT)
        );
        assert_eq!(deliver("", "=https", &message("x", "")), Err(REFUSED));
    }

    #[test]
    fn what_was_sent_is_no_draft_any_more_and_what_was_written_since_is_one() {
        let (root, places) = crate::tests::profile("feedback-draft", &[]).unwrap();
        let draft = |text: &str| Draft {
            text: text.into(),
            email: " a@b.example".into(),
            asked: vec![],
        };
        let held = Mutex::new(None);
        keep(&places, &held, draft("It froze")).unwrap();
        arrived(&places, &held, &message("It froze", " a@b.example")).unwrap();
        let left = feedback::draft(&places).unwrap();
        keep(&places, &held, draft("It froze again")).unwrap();
        arrived(&places, &held, &message("It froze", " a@b.example")).unwrap();
        let since = feedback::draft(&places).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(left, None);
        assert_eq!(since, Some(draft("It froze again")));
    }

    #[test]
    fn a_version_names_what_it_finished_by_the_start_of_a_number() {
        assert_eq!(finished("# one\n\n 0a \nff\n"), ["0a", "ff"]);
        for number in finished(DONE) {
            let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            assert!(
                number.len() == feedback::NUMBER && number.bytes().all(hex),
                "{number} is not the start of a message's number"
            );
        }
        assert!(id("It crashes", "").len() > feedback::NUMBER);
    }

    #[test]
    fn a_repeated_message_keeps_its_id_and_another_gets_its_own() {
        let one = id("It crashes", "");
        assert_eq!(one.len(), 32);
        assert_eq!(one, id("It crashes", " "));
        assert_ne!(one, id("It crashes", "a@b.example"));
        assert_ne!(one, id("It crashes.", ""));
    }
}
