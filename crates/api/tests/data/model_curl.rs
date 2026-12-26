//! A scripted curl for the model fetch tests. It has no network code.
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn main() {
    let exe = env::current_exe().unwrap();
    let root = exe.parent().unwrap();
    let args: Vec<_> = env::args_os().skip(1).collect();
    assert_eq!(
        args[..17],
        [
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--globoff",
            "--proto",
            "=https",
            "--location",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1000",
            "--speed-time",
            "60",
            "--max-time",
        ]
    );
    assert_eq!(args[17], "1800");
    assert_eq!(args[18], "--max-filesize");
    let missing: u64 = args[19].to_str().unwrap().parse().unwrap();
    assert_eq!(args[20..23], ["--continue-at", "-", "--output"]);
    let part = Path::new(&args[23]);
    assert!(part.is_absolute());
    assert_eq!(args[24], "--write-out");
    assert_eq!(
        args[25],
        "%{stderr}redirect=%{redirect_url} code=%{response_code}\\n"
    );
    let url = args[26].to_str().unwrap();
    assert_eq!(args.len(), 27);
    assert_eq!(std::io::stdin().read(&mut [0]).unwrap(), 0);

    let offset = fs::metadata(part).map_or(0, |m| m.len());
    let log_path = root.join("calls");
    let count = fs::read_to_string(&log_path)
        .unwrap_or_default()
        .lines()
        .count();
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .unwrap();
    writeln!(log, "{url} {missing} {offset}").unwrap();
    let script = fs::read_to_string(root.join("script")).unwrap();
    let (action, value) = script
        .lines()
        .nth(count)
        .unwrap_or("fail|unexpected extra invocation")
        .split_once('|')
        .unwrap();
    eprintln!("diagnostic above the last line");
    if matches!(action, "redirect" | "ignore" | "fail" | "too-big") {
        let (code, response, redirect) = match action {
            "redirect" => (47, 302, value),
            "ignore" => (33, 200, ""),
            "too-big" => (63, 200, ""),
            _ => (22, 404, ""),
        };
        eprintln!("curl diagnostic {action}: {value}");
        eprintln!("redirect={redirect} code={response}");
        std::process::exit(code);
    }

    let body = fs::read(root.join(value)).unwrap();
    let mut file = fs::OpenOptions::new().append(true).open(part).unwrap();
    let rest = &body[offset as usize..];
    match action {
        "pause" | "orphan" | "cut" | "short" => {
            file.write_all(&rest[..rest.len() / 2]).unwrap();
            file.sync_all().unwrap();
        }
        "write" => {
            let _ = file.write_all(rest);
        }
        _ => panic!("unknown fixture action {action}"),
    }
    if matches!(action, "pause" | "orphan") {
        fs::write(root.join("paused"), b"").unwrap();
        let start = Instant::now();
        while !root.join("release").exists() {
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "curl fixture was abandoned"
            );
            thread::sleep(Duration::from_millis(10));
        }
        if action == "orphan" {
            file.write_all(b"!").unwrap();
            file.sync_all().unwrap();
        }
        drop(file);
        fs::write(root.join("released"), b"").unwrap();
        return;
    }
    drop(file);
    if action == "cut" {
        eprintln!("transfer cut short");
        eprintln!("redirect= code=200");
        std::process::exit(18);
    }
    eprintln!("redirect= code={}", if offset == 0 { 200 } else { 206 });
}
