use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    sync::mpsc,
};

struct Home(PathBuf, Places);
impl Home {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("jsr-update-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let p = |n: &str| root.join(n);
        let places = Places {
            settings: p("settings"),
            data: p("data"),
            models: p("models"),
            run: p("run"),
        };
        Self(root, places)
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(self.1.run.join(FOLDER)).into_iter().flatten();
        let mut names: Vec<_> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn key(seed: u8) -> (SigningKey, Keys) {
    let key = SigningKey::from_bytes(&[seed; 32]);
    let keys = Keys::trial(&STANDARD.encode(key.verifying_key().to_bytes()));
    (key, keys)
}

fn release(key: &SigningKey, version: &str, bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let list = format!(
        r#"{{"version":"{version}","files":{{"ubuntu-amd64":{{"name":"a-{version}.deb","size":{},"sha256":"{hash}"}}}}}}"#,
        bytes.len()
    )
    .into_bytes();
    let signed = key.sign(&[jsr_update::PREFACE, &list].concat());
    (list, STANDARD.encode(signed.to_bytes()).into_bytes())
}

/// Serves these bytes to each request in turn. `cut`: how many of them before the line goes dead.
fn server(bytes: Vec<u8>, cuts: Vec<Option<usize>>) -> (Source, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let served = thread::spawn(move || {
        let mut heads = vec![];
        for cut in cuts {
            let mut stream = BufReader::new(listener.accept().unwrap().0);
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                stream.read_line(&mut head).unwrap();
            }
            let from = head.lines().find_map(|l| {
                l.strip_prefix("Range: bytes=")?
                    .strip_suffix('-')?
                    .parse()
                    .ok()
            });
            let at: usize = from.unwrap_or(0);
            let status = if from.is_some() {
                let all = bytes.len();
                format!(
                    "206 Partial Content\r\nContent-Range: bytes {at}-{}/{all}",
                    all - 1
                )
            } else {
                "200 OK".into()
            };
            let rest = &bytes[at..];
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                rest.len()
            );
            let _ = stream.get_mut().write_all(answer.as_bytes());
            let _ = stream
                .get_mut()
                .write_all(&rest[..cut.unwrap_or(rest.len()).min(rest.len())]);
            heads.push(head);
        }
        heads
    });
    (Source::Here(base), served)
}

fn get(home: &Home, told: &(Vec<u8>, Vec<u8>), keys: &Keys, from: &Source) -> Result<(), Why> {
    fetch(
        &home.1,
        (&told.0, &told.1),
        keys,
        (System::Ubuntu, from),
        &Stop::default(),
    )
}

fn nowhere() -> Source {
    Source::Here("http://127.0.0.1:1".into())
}

fn waiting(home: &Home, keys: &Keys, own: &str) -> Option<Ready> {
    ready(&home.1, keys, System::Ubuntu, Version::read(own).unwrap())
}

#[test]
fn a_cut_download_goes_on_and_is_ready_only_when_whole() {
    let home = Home::new("cut");
    let (signer, keys) = key(1);
    let bytes: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
    let told = release(&signer, "0.9.2", &bytes);
    let (from, served) = server(bytes.clone(), vec![Some(70_000), None]);
    assert_eq!(get(&home, &told, &keys, &from), Err(Why::NoAnswer));
    assert!(waiting(&home, &keys, "0.9.1").is_none(), "half of it");
    assert_eq!(get(&home, &told, &keys, &from), Ok(()));
    let heads = served.join().unwrap();
    assert!(heads[1].contains("Range: bytes=70000-"), "{}", heads[1]);
    for head in &heads {
        assert!(
            head.starts_with("GET /a-0.9.2.deb HTTP/1.1")
                && head.contains("User-Agent: JustSearch\r\n")
        );
    }
    let mut ready = waiting(&home, &keys, "0.9.1").unwrap();
    let mut read = vec![];
    ready.whole().unwrap().unwrap();
    File::open(&ready.path)
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    assert!(read == bytes);
    assert_eq!(home.names(), ["package-a-0.9.2.deb", LIST, SIGNATURE]);
    assert_eq!(
        get(&home, &told, &keys, &nowhere()),
        Ok(()),
        "not fetched twice"
    );
    assert!(waiting(&home, &keys, "0.9.2").is_none(), "the same version");
    assert!(waiting(&home, &keys, "0.10.0").is_none(), "an older one");
    assert!(ready.has_room());
    ready.package.size = u64::MAX / 5;
    assert!(!ready.has_room(), "no disk unpacks that");
}

#[test]
fn nothing_is_fetched_or_ready_without_our_signature() {
    let home = Home::new("unsigned");
    let ((signer, keys), (stranger, _)) = (key(1), key(2));
    let told = release(&stranger, "0.9.2", b"abc");
    assert_eq!(get(&home, &told, &keys, &nowhere()), Err(Why::Wrong));
    assert!(!home.1.run.exists(), "nothing is even made");
    let told = release(&signer, "0.9.2", b"abc");
    let (from, served) = server(b"abc".to_vec(), vec![None]);
    get(&home, &told, &keys, &from).unwrap();
    served.join().unwrap();
    let folder = home.1.run.join(FOLDER);
    // Another program of the same person at work.
    let other = release(&stranger, "0.9.3", b"xyz");
    fs::write(folder.join(LIST), &other.0).unwrap();
    assert!(waiting(&home, &keys, "0.9.1").is_none(), "another list");
    fs::write(folder.join(LIST), &told.0).unwrap();
    let ready = waiting(&home, &keys, "0.9.1").unwrap();
    fs::write(folder.join("package-a-0.9.2.deb"), b"abd").unwrap();
    assert!(
        ready.whole().unwrap().is_none(),
        "other bytes of the same size"
    );
}

#[test]
fn wrong_bytes_do_not_stay() {
    let home = Home::new("wrong");
    let (signer, keys) = key(1);
    let told = release(&signer, "0.9.2", b"abc");
    for (sent, why) in [(&b"abd"[..], Why::Wrong), (b"ab", Why::NoAnswer)] {
        let (from, served) = server(sent.to_vec(), vec![None]);
        assert_eq!(get(&home, &told, &keys, &from), Err(why), "{sent:?}");
        served.join().unwrap();
        assert!(waiting(&home, &keys, "0.9.1").is_none());
        let _ = fs::remove_file(home.1.run.join(FOLDER).join(PART));
    }
    let (from, served) = server(vec![7; 3_000_000], vec![None]);
    assert!(get(&home, &told, &keys, &from).is_err());
    served.join().unwrap();
    let left = size(&home.1.run.join(FOLDER).join(PART)).unwrap_or(0);
    assert!(left <= 3, "never more than the list names: {left}");
}

#[test]
fn a_no_ends_the_download_at_once_and_takes_everything() {
    let home = Home::new("no");
    let (signer, keys) = key(1);
    let bytes = vec![5; 100_000];
    let told = release(&signer, "0.9.2", &bytes);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let from = Source::Here(format!("http://{}", listener.local_addr().unwrap()));
    let stop = Stop::default();
    let (done, ended) = mpsc::channel();
    thread::scope(|s| {
        s.spawn(|| {
            let got = fetch(
                &home.1,
                (&told.0, &told.1),
                &keys,
                (System::Ubuntu, &from),
                &stop,
            );
            done.send(got).unwrap();
        });
        let silent = listener.accept().unwrap();
        assert_eq!(discard(&home.1), Err(Why::Busy), "it is still loading");
        stop.now();
        let got = ended.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(got, Err(Why::Stopped));
        drop(silent);
    });
    fs::write(home.1.run.join(FOLDER).join("mine.txt"), "x").unwrap();
    discard(&home.1).unwrap();
    assert_eq!(home.names(), ["mine.txt"], "a stranger's file stays");
    let after = fetch(
        &home.1,
        (&told.0, &told.1),
        &keys,
        (System::Ubuntu, &from),
        &stop,
    );
    assert_eq!(after, Err(Why::Stopped), "and nothing begins anew");
    assert_eq!(home.names(), ["mine.txt"]);
    let (from, served) = server(bytes, vec![None]);
    get(&home, &told, &keys, &from).unwrap();
    served.join().unwrap();
    assert!(
        waiting(&home, &keys, "0.9.1").is_some(),
        "beside a stranger's file"
    );
}

#[test]
fn another_version_takes_the_place_of_the_one_that_waited() {
    let home = Home::new("another");
    let (signer, keys) = key(1);
    for (version, bytes) in [("0.9.2", &b"abc"[..]), ("0.9.3", b"defg")] {
        let (from, served) = server(bytes.to_vec(), vec![None]);
        get(&home, &release(&signer, version, bytes), &keys, &from).unwrap();
        served.join().unwrap();
        assert_eq!(
            waiting(&home, &keys, "0.9.1")
                .unwrap()
                .release
                .version
                .to_string(),
            version
        );
        assert_eq!(home.names().len(), 3, "one at a time");
    }
}
