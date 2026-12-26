//! The runner's real blocked-pipe deadline (a page write that cannot complete), with its
//! planted fault `runner-answer-before-write`. Not a test cargo runs by default
//! (`test = false`): only the part's slow check runs it, `slow/run.sh`.
#![cfg(target_os = "linux")]
use jsr_scans::runner::{MAX_PIXELS, PageResult, Runner};
use std::time::Duration;

#[test]
fn runner_answer_waits_for_complete_page_write() {
    let folder = std::env::temp_dir().join(format!("jsr-early-answer-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let marker = folder.join("answered");
    let script = r#"
import os,pathlib,struct,sys,time
def frame(b): return struct.pack('<Q',len(b))+b
sys.stdout.buffer.write(frame(bytes([0]))); sys.stdout.buffer.flush()
h=sys.stdin.buffer.read(20)
number=b''
if h[:4]==b'P3RQ':
    h+=sys.stdin.buffer.read(8); number=h[4:12]
sys.stdout.buffer.write(frame(bytes([2])+number+bytes(4))); sys.stdout.buffer.flush()
pathlib.Path(sys.argv[1]).write_text(str(os.getpid()))
time.sleep(30)
"#;
    let mut owner = Runner::new(
        vec![
            "/usr/bin/python3".into(),
            "-c".into(),
            script.into(),
            marker.as_os_str().into(),
        ],
        Duration::from_secs(1),
        MAX_PIXELS,
    )
    .unwrap();
    let result = owner.recognize(2000, 1000, &vec![255; 2_000_000]).unwrap();
    owner.close().unwrap();
    let pid = std::fs::read_to_string(&marker).unwrap();
    let reaped = !std::path::Path::new(&format!("/proc/{pid}")).exists();
    std::fs::remove_dir_all(folder).unwrap();
    assert!(
        matches!(result, PageResult::Timeout | PageResult::Died),
        "blocked input returned {result:?}"
    );
    assert!(reaped);
}
