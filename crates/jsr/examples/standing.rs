//! What a look at how things stand costs a window (`jsr_api::personal::Standing`), beside one
//! that reads everything: `standing <programs-folder> <looks> <milliseconds between>`.
//!
//! Before each look the file `/look-<number>` is asked for, which is never there: `strace -e
//! trace=file` then shows look by look what the system was asked, to count from outside.
use jsr_api::{Mine, personal::Standing};
use std::{path::PathBuf, time::Duration};

/// The processor time of this program so far.
fn spent() -> Duration {
    let text = std::fs::read_to_string("/proc/self/schedstat").unwrap_or_default();
    let nanos = text.split(' ').next().and_then(|n| n.parse().ok());
    Duration::from_nanos(nanos.unwrap_or(0))
}

fn main() -> Result<(), jsr_api::Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let number = |at: usize| args.get(at).and_then(|n| n.parse().ok()).unwrap_or(1u64);
    let programs = PathBuf::from(args.first().map_or(".", String::as_str));
    let mut standing = Standing::default();
    for look in 0..number(1) {
        if look > 0 {
            std::thread::sleep(Duration::from_millis(number(2)));
        }
        let _ = std::fs::metadata(format!("/look-{look}"));
        let before = spent();
        let found = standing.look(&programs)?;
        let took = spent() - before;
        println!(
            "look {look} asked {} took {} us, commit {}, listed {}",
            standing.asked(),
            took.as_micros(),
            found.view.json["index"]["commit"],
            found.view.json["files"]["listed"],
        );
    }
    let _ = std::fs::metadata("/look-whole");
    let mine = Mine::new(&programs)?;
    let before = spent();
    let _ = mine.settings()?;
    let _ = mine.state();
    println!("whole took {} us", (spent() - before).as_micros());
    Ok(())
}
