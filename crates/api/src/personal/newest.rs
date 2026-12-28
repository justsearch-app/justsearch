//! What the newest release says of itself. The system's curl fetches the small list that lies beside
//! every release, and its signature; nothing goes along but the name JustSearch. What the list
//! says is words. The one address it leads to is that of its own signature, by its number.
use super::{
    models::{allowed as listed, curl},
    update::{self, Source},
};
use jsr_engine::plant;
use jsr_settings::updates::News;
use jsr_update::{Keys, System, Version};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Read,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread,
    time::{Duration, Instant},
};

const ADDRESS: &str =
    "https://github.com/justsearch-app/justsearch/releases/latest/download/version.json";
const REDIRECTS: usize = 4;
const LARGEST: u64 = 16 * 1024;
/// The code and where it leads, after the answer.
const LINE: u64 = 8 * 1024;
/// For all of it, redirects included.
const PATIENCE: Duration = Duration::from_secs(15);
/// What curl gets beyond its own time before it is ended.
const GRACE: Duration = Duration::from_secs(2);
/// Letters of what changed.
const LETTERS: usize = 200;

pub const NO_ANSWER: &str = "Couldn’t look. Check your internet connection and try again.";
pub const NO_CURL: &str = "Couldn’t look. JustSearch needs the program curl for this.";
/// Only a build for trying things out can ask a server on this computer, and give itself a number.
pub fn trial(name: &str) -> Option<String> {
    if cfg!(any(debug_assertions, feature = "trial")) {
        std::env::var(name).ok()
    } else {
        None
    }
}

pub fn address() -> (String, &'static str) {
    match trial("JUSTSEARCH_UPDATES_ADDRESS") {
        Some(local) if local.starts_with("http://127.0.0.1:") => (local, "=http"),
        _ => (ADDRESS.into(), "=https"),
    }
}

pub const SYSTEM: System = if cfg!(windows) {
    System::Windows
} else {
    System::Ubuntu
};

/// The release this program is; none for a build that isn't one.
pub fn own() -> Option<Version> {
    let named = option_env!("JUSTSEARCH_BUILD").map(str::to_owned);
    let build = trial("JUSTSEARCH_UPDATES_BUILD").or(named)?;
    Version::read(build.split(' ').next()?)
}

/// The key a release's list has to be signed with. A build for trying things out can have another.
pub fn keys() -> Keys {
    #[cfg(any(debug_assertions, feature = "trial"))]
    if let Some(key) = trial("JUSTSEARCH_UPDATES_KEY") {
        return Keys::trial(&key);
    }
    Keys::of_releases()
}

/// Where the packages lie: beside the list.
pub fn source() -> Source {
    #[cfg(any(debug_assertions, feature = "trial"))]
    if let (address, "=http") = address()
        && let Some((base, _)) = address.rsplit_once('/')
    {
        return Source::Here(base.into());
    }
    Source::GitHub
}

/// The file beside a release. It comes from outside: what isn't a version number and short plain
/// words is left out, and what is unknown is passed over, so that later releases can say more.
pub fn understood(bytes: &[u8]) -> Option<News> {
    let told: Value = serde_json::from_slice(bytes).ok()?;
    let version = |value: &Value| {
        value
            .as_str()
            .filter(|v| Version::read(v).is_some())
            .map(str::to_owned)
    };
    let changes: BTreeMap<_, _> = ["en", "de"]
        .into_iter()
        .filter_map(|language| {
            let words = told["changes"][language].as_str()?;
            let words: Vec<_> = words
                .split(|c: char| c.is_whitespace() || c.is_control() || unseen(c))
                .filter(|word| !word.is_empty())
                .collect();
            let words: String = words.join(" ").chars().take(LETTERS).collect();
            (!words.is_empty()).then(|| (language.to_owned(), words))
        })
        .collect();
    Some(News {
        version: version(&told["version"])?,
        changes,
        again_before: version(&told["again_before"]),
    })
}

/// Marks that turn the direction of what follows, or can't be seen.
fn unseen(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// The curl that is asking, so that closing the window ends it.
#[derive(Clone, Default)]
pub struct Asking(Arc<Mutex<(Option<Child>, bool)>>);

impl Asking {
    fn held(&self) -> MutexGuard<'_, (Option<Child>, bool)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn end(&self) {
        let mut held = self.held();
        held.1 = true;
        if let Some(child) = held.0.as_mut()
            && !plant("updates-asked-after-closing")
        {
            let _ = child.kill();
        }
    }

    /// What this says when it ends well, and in time.
    fn hear(&self, mut command: Command, time: Duration) -> Result<Vec<u8>, &'static str> {
        let out = {
            let mut held = self.held();
            if held.1 {
                return Err(NO_ANSWER);
            }
            let mut child = command.spawn().map_err(|_| NO_CURL)?;
            let out = child.stdout.take();
            held.0 = Some(child);
            out
        };
        // Read beside this, so that a curl that doesn't keep its own time ends as well. One that
        // says more than is read loses its pipe and ends by itself.
        let (tell, told) = mpsc::channel();
        let reading = thread::Builder::new().spawn(move || {
            let mut said = vec![];
            let read = out.map(|out| out.take(LARGEST + LINE).read_to_end(&mut said));
            let _ = tell.send(matches!(read, Some(Ok(_))).then_some(said));
        });
        let said = match reading {
            Ok(_) => told.recv_timeout(time + GRACE).ok().flatten(),
            Err(_) => None,
        };
        let child = self.held().0.take();
        let ended = child.is_some_and(|mut child| {
            if said.is_none() && !plant("updates-asked-without-end") {
                let _ = child.kill();
            }
            child.wait().is_ok_and(|status| status.success())
        });
        // As much as is read at all may have been cut.
        let cut = |said: &Vec<u8>| said.len() as u64 >= LARGEST + LINE;
        said.filter(|said| ended && (!cut(said) || plant("updates-cut-address-followed")))
            .ok_or(NO_ANSWER)
    }

    /// The answer to one address: its code, where it leads, and its bytes.
    fn once(
        &self,
        url: &str,
        protocol: &str,
        time: Duration,
    ) -> Result<(u16, String, Vec<u8>), &'static str> {
        let curl = curl().ok_or(NO_CURL)?;
        let mut command = Command::new(curl);
        jsr_sys::no_window(&mut command)
            .args(["-q", "--silent", "--globoff", "--proto", protocol])
            .args(["--connect-timeout", "10", "--max-time"])
            .arg(format!("{:.1}", time.as_secs_f32().max(0.1)))
            .args(["--max-filesize", &LARGEST.to_string()])
            .args(["--user-agent", "JustSearch", "--output", "-", "--write-out"])
            .args(["\n%{response_code} %{redirect_url}", url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut said = self.hear(command, time)?;
        let at = said.iter().rposition(|&b| b == b'\n').ok_or(NO_ANSWER)?;
        let line = String::from_utf8(said.split_off(at + 1)).map_err(|_| NO_ANSWER)?;
        said.pop();
        let (code, to) = line.split_once(' ').ok_or(NO_ANSWER)?;
        if said.len() as u64 > LARGEST {
            return Err(NO_ANSWER);
        }
        Ok((code.parse().map_err(|_| NO_ANSWER)?, to.to_owned(), said))
    }

    /// What the newest release says of itself. With a key at hand only what is signed counts, and
    /// the signature is that of the very version the list names.
    pub fn ask(&self, address: (String, &'static str), keys: &Keys) -> Result<Heard, &'static str> {
        let began = Instant::now();
        let list = self.body(address.clone(), began)?;
        let news = understood(&list).ok_or(NO_ANSWER)?;
        if keys.is_empty() {
            return Ok(Heard { news, signed: None });
        }
        let version = Version::read(&news.version).ok_or(NO_ANSWER)?;
        let at = match address {
            (list, "=http") => (format!("{list}.sig"), "=http"),
            _ => (update::address(version, "version.json.sig"), "=https"),
        };
        let signature = self.body(at, began)?;
        keys.read(&list, &signature).ok_or(NO_ANSWER)?;
        Ok(Heard {
            news,
            signed: Some((list, signature)),
        })
    }

    fn body(
        &self,
        (mut url, protocol): (String, &str),
        began: Instant,
    ) -> Result<Vec<u8>, &'static str> {
        for _ in 0..=REDIRECTS {
            let left = PATIENCE.checked_sub(began.elapsed()).ok_or(NO_ANSWER)?;
            match self.once(&url, protocol, left)? {
                (200, _, body) => return Ok(body),
                (301 | 302 | 303 | 307 | 308, to, _) if allowed(&to) => url = to,
                _ => break,
            }
        }
        Err(NO_ANSWER)
    }
}

fn allowed(to: &str) -> bool {
    listed(to, &update::HOSTS) || plant("updates-follow-anywhere")
}

/// A look's answer: its words, and the list with its signature where one was asked for.
#[derive(Debug, PartialEq)]
pub struct Heard {
    pub news: News,
    pub signed: Option<(Vec<u8>, Vec<u8>)>,
}

#[path = "newest_tests.rs"]
#[cfg(test)]
mod newest_tests;
