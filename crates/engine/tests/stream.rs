//! Exercise the engine process boundary with a separate test reader.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic)]

use jsr_engine::{
    Bounds,
    helper::{HelperResult, Readers, stream::TwoLanes},
};
use std::{
    fs,
    io::{Seek, SeekFrom},
    path::PathBuf,
    time::Duration,
};

struct Test {
    root: PathBuf,
    readers: TwoLanes,
}

impl Test {
    fn new(case: &str) -> Self {
        let root = std::env::temp_dir().join(format!("jsr-stream-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        let readers = TwoLanes::new(vec![
            "python3".into(),
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/stream_helper.py")
                .into_os_string(),
            root.join("log").into_os_string(),
            case.into(),
        ]);
        Self { root, readers }
    }

    fn read(&self, value: &str, ms: u64) {
        let path = self.root.join("file");
        fs::write(&path, value).unwrap();
        let mut file = fs::File::open(path).unwrap();
        file.seek(SeekFrom::End(0)).unwrap(); // This is where fingerprinting leaves the file.
        let bounds = Bounds {
            ms,
            ..Bounds::default()
        };
        let HelperResult::Answer(answer) = self
            .readers
            .read(b"test.txt", &mut file, "text", &bounds)
            .unwrap()
        else {
            panic!("no answer for {value}");
        };
        assert_eq!(answer.outcome().unwrap(), "full");
        assert_eq!(answer.text().unwrap(), value);
        assert_eq!(answer.parts.len(), 2);
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("log")).unwrap()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn falls_back(case: &str) {
    let t = Test::new(case);
    t.read("neighbor before", 1000);
    if case == "unsolicited" {
        fs::write(t.root.join("log.release"), []).unwrap();
    }
    let value = if case == "hang" {
        "pending pipe write ".repeat(16_384)
    } else {
        "retry from byte zero".to_string()
    };
    t.read(&value, 1000);
    t.read("neighbor after", 1000);
    let log = t.log();
    let starts: Vec<_> = log
        .lines()
        .filter_map(|l| l.strip_prefix("start "))
        .collect();
    let [first, fresh, last] = starts.as_slice() else {
        panic!("expected stream, fresh, stream for {case}: {log:.500}");
    };
    let first = first.strip_suffix(" stream").unwrap();
    let last = last.strip_suffix(" stream").unwrap();
    assert_ne!(first, last);
    assert!(fresh.ends_with(" text"));
    let fault = format!("fault {first} {case}\n");
    assert!(log.contains(&format!("request {first} 1\n")));
    assert!(log.contains(&fault), "{log:.500}");
    if case != "unsolicited" {
        assert!(
            log.contains(&format!("request {first} 2\n{fault}")),
            "{log:.500}"
        );
    }
    assert!(log.contains(&format!("request {last} 1\n")));
    let hex: String = value
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        log.lines()
            .filter_map(|l| l.strip_prefix("fresh "))
            .collect::<Vec<_>>(),
        [hex]
    );
    #[cfg(target_os = "linux")]
    assert!(
        !PathBuf::from(format!("/proc/{first}")).exists(),
        "faulted process left alive"
    );
}

#[test]
fn stream_retries_a_death() {
    falls_back("crash");
}
#[test]
fn stream_retries_a_pipe_stalled_during_send() {
    falls_back("hang");
}
#[test]
fn stream_retries_a_slow_reading() {
    falls_back("slow");
}
#[test]
fn stream_retries_a_memory_refusal() {
    falls_back("memory");
}
#[test]
fn stream_retries_unread_input() {
    falls_back("unread");
}
#[test]
fn stream_retries_junk() {
    falls_back("junk");
}
#[test]
fn stream_rejects_a_duplicate_reply() {
    falls_back("extra");
}
#[test]
fn stream_rejects_an_early_reply() {
    falls_back("early");
}
#[test]
fn stream_rejects_an_unsolicited_reply() {
    falls_back("unsolicited");
}
#[test]
fn stream_rejects_a_partial_reply() {
    falls_back("partial");
}
#[test]
fn stream_rejects_an_oversized_reply() {
    falls_back("oversized");
}
#[test]
fn stream_rejects_a_closed_output_pipe() {
    falls_back("closed");
}
#[test]
fn stream_rejects_a_recognition_part() {
    falls_back("recognize");
}
#[test]
fn stream_rejects_malformed_parts() {
    falls_back("malformed");
}

#[test]
fn stream_time_counts_from_each_send() {
    let t = Test::new("time");
    t.read("first result", 1000);
    std::thread::sleep(Duration::from_millis(1050));
    t.read("second result", 1000);
    let log = t.log();
    assert_eq!(
        log.lines().filter(|l| l.starts_with("start ")).count(),
        1,
        "{log}"
    );
    assert!(
        log.lines()
            .any(|l| l.starts_with("request ") && l.ends_with(" 2")),
        "{log}"
    );
}
