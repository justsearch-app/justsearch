use super::*;
use serde_json::json;
use std::{
    io::{self, BufRead, BufReader, Write},
    net::TcpListener,
};

/// Answers one request after the other with these, and gives what was asked.
fn server(answers: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/version.json", listener.local_addr().unwrap());
    let served = thread::spawn(move || {
        let mut heads = vec![];
        for answer in answers {
            let mut stream = BufReader::new(listener.accept().unwrap().0);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                stream.read_line(&mut head).unwrap();
            }
            heads.push(head);
            // It may have heard enough.
            let _ = stream.get_mut().write_all(answer.as_bytes());
        }
        heads
    });
    (address, served)
}

fn answer(status: &str, more: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{more}\r\n{body}"
    )
}

fn ask(answers: Vec<String>) -> (Result<News, &'static str>, Vec<String>) {
    let (address, served) = server(answers);
    let heard = Asking::default().ask((address, "=http"), &Keys::trial(""));
    (heard.map(|heard| heard.news), served.join().unwrap())
}

#[test]
fn the_request_names_nothing_but_justsearch() {
    let (news, heads) = ask(vec![answer("200 OK", "", r#"{"version":"0.9.2"}"#)]);
    assert_eq!(news.unwrap().version, "0.9.2");
    let mut lines: Vec<_> = heads[0].trim_end().lines().collect();
    lines.retain(|line| !line.starts_with("Host: 127.0.0.1:"));
    assert_eq!(
        lines,
        [
            "GET /version.json HTTP/1.1",
            "User-Agent: JustSearch",
            "Accept: */*"
        ]
    );
}

#[test]
fn only_a_whole_answer_of_the_right_kind_counts() {
    let whole = r#"{"version":"9.0.0"}"#;
    for wrong in [
        answer("404 Not Found", "", whole),
        answer("500 Internal Server Error", "", whole),
        answer("204 No Content", "", ""),
        answer("200 OK", "", "<html>9.0.0</html>"),
        answer("200 OK", "", r#"{"version":"9.0"}"#),
        answer("200 OK", "", &format!("{whole}{}", " ".repeat(20_000))),
        format!("HTTP/1.1 200 OK\r\nContent-Length: 90\r\nConnection: close\r\n\r\n{whole}"),
        String::new(),
    ] {
        let (news, _) = ask(vec![wrong.clone()]);
        assert_eq!(news, Err(NO_ANSWER), "{}", &wrong[..wrong.len().min(90)]);
    }
    let endless = format!("HTTP/1.1 200 OK\r\n\r\n{}", "9".repeat(3_000_000));
    assert_eq!(ask(vec![endless]).0, Err(NO_ANSWER));
}

#[test]
fn a_redirect_leads_to_github_only() {
    for to in [
        "https://github.com.example.org/version.json",
        "https://example.org/version.json",
        "http://github.com/version.json",
        "file:///etc/hostname",
    ] {
        assert!(!allowed(to), "{to}");
    }
    assert!(allowed(
        "https://github.com/a/b/releases/download/v1/version.json"
    ));
    assert!(allowed(
        "https://release-assets.githubusercontent.com/x?sig=1%2F2&a=b"
    ));
    // To another server on this computer: it is never asked.
    let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let to = format!("Location: http://{}/\r\n", elsewhere.local_addr().unwrap());
    assert_eq!(ask(vec![answer("302 Found", &to, "")]).0, Err(NO_ANSWER));
    assert!(elsewhere.accept().is_err());
}

#[test]
fn a_redirect_without_end_ends_the_asking() {
    let began = Instant::now();
    for letters in [30_000, 60_000, 95_000] {
        let to = format!("Location: https://github.com/{}\r\n", "a".repeat(letters));
        let (address, served) = server(vec![answer("302 Found", &to, "")]);
        let led = Asking::default().once(&address, "=http", PATIENCE);
        assert_eq!(
            led.err(),
            Some(NO_ANSWER),
            "cut, so not followed: {letters}"
        );
        served.join().unwrap();
    }
    assert!(began.elapsed() < PATIENCE, "{:?}", began.elapsed());
}

/// Something that is started as curl is and never says a word nor ends.
#[cfg(unix)]
#[test]
fn a_curl_that_keeps_no_time_is_ended() {
    let asking = Asking::default();
    let mut silent = Command::new("sleep");
    silent.arg("40").stdout(Stdio::piped());
    let began = Instant::now();
    assert!(asking.hear(silent, Duration::from_millis(100)).is_err());
    assert!(began.elapsed() < Duration::from_secs(20), "ended");
}

#[test]
fn a_closed_window_ends_the_asking() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", silent.local_addr().unwrap());
    let asking = Asking::default();
    let going = asking.clone();
    let asked = thread::spawn(move || going.ask((address, "=http"), &Keys::trial("")));
    let mut stream = silent.accept().unwrap().0;
    let began = Instant::now();
    asking.end();
    assert_eq!(asked.join().unwrap(), Err(NO_ANSWER));
    assert!(began.elapsed() < PATIENCE / 2, "ended, not run out");
    // Curl is gone, so nothing holds the connection any more.
    stream.set_read_timeout(Some(PATIENCE / 3)).unwrap();
    let mut rest = vec![];
    let closed = match stream.read_to_end(&mut rest) {
        Ok(_) => true,
        Err(e) => e.kind() == io::ErrorKind::ConnectionReset,
    };
    assert!(closed);
    assert_eq!(
        asking.ask(("http://127.0.0.1:1/".into(), "=http"), &Keys::trial("")),
        Err(NO_ANSWER)
    );
}

#[test]
fn what_changed_is_short_plain_words() {
    let long = "ä".repeat(1000);
    let told = json!({"version":"1.0.0","again_before":"<b>","changes":{"en":" Finds\n\u{202e}more\u{7} ","de":long,"fr":"non"}});
    let news = understood(told.to_string().as_bytes()).unwrap();
    assert_eq!(news.changes["en"], "Finds more");
    assert_eq!(news.changes["de"].chars().count(), LETTERS);
    assert_eq!((news.changes.len(), news.again_before), (2, None));
    let bare = understood(br#"{"version":"1.0.0","changes":"x","again_before":7}"#).unwrap();
    assert!(bare.changes.is_empty());
}

/// What the next release says of itself is read by this program as it was meant.
#[test]
fn the_file_beside_a_release_is_understood_and_says_what_changed_in_each_language() {
    let bytes = include_bytes!("../../../../packaging/news.json");
    let news = understood(bytes).unwrap();
    let told: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(
        json!(news.changes),
        told["changes"],
        "nothing cut or left out"
    );
    assert_eq!(news.changes.len(), 2);
    assert_eq!(json!(news.again_before), told["again_before"]);
}

/// With a key at hand a release counts only under its signature, and what counted is handed on.
#[test]
fn an_unsigned_or_wrongly_signed_release_is_no_answer() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::{Signer, SigningKey};
    let sign = |seed: u8, list: &str| {
        let key = SigningKey::from_bytes(&[seed; 32]);
        STANDARD.encode(
            key.sign(&[jsr_update::PREFACE, list.as_bytes()].concat())
                .to_bytes(),
        )
    };
    let own = SigningKey::from_bytes(&[1; 32]).verifying_key().to_bytes();
    let keys = Keys::trial(&STANDARD.encode(own));
    let list = r#"{"version":"0.9.2"}"#;
    let hear = |status: &str, signature: &str| {
        let (address, served) = server(vec![
            answer("200 OK", "", list),
            answer(status, "", signature),
        ]);
        let heard = Asking::default().ask((address, "=http"), &keys);
        (heard, served.join().unwrap())
    };
    let right = sign(1, list);
    let (heard, heads) = hear("200 OK", &right);
    let heard = heard.unwrap();
    assert_eq!(heard.news.version, "0.9.2");
    assert_eq!(
        heard.signed,
        Some((list.into(), right.clone().into_bytes()))
    );
    assert!(
        heads[1].starts_with("GET /version.json.sig HTTP/1.1"),
        "{}",
        heads[1]
    );
    for (status, signature) in [
        ("404 Not Found", right.as_str()),
        ("200 OK", ""),
        ("200 OK", &sign(2, list)),
        ("200 OK", &sign(1, r#"{"version":"0.9.3"}"#)),
    ] {
        assert_eq!(
            hear(status, signature).0,
            Err(NO_ANSWER),
            "{status} {signature}"
        );
    }
}
