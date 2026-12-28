#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Recordings are found by what is said in them once the person took the speech model
//! (crates/listen README), here with a stand-in for its program.
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, copy_program, name, success};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const SAID: &str = "Welcome everybody to the yearly meeting\n\
    The old greenhouse gets a new roof in April\n\
    Und die Mirabellen sind dieses Jahr sehr sauer\n";

struct Kit {
    home: Home,
    /// The program with its neighbours.
    programs: PathBuf,
}

impl Kit {
    fn new() -> Self {
        let home = Home::new();
        let programs = home.folder("programs");
        copy_program(env!("CARGO_BIN_EXE_jsr"), programs.join("jsr"));
        fs::write(programs.join("libonnxruntime.so.1.31.1"), "a stand-in").unwrap();
        fs::write(programs.join("said"), SAID).unwrap();
        let embed = programs.join("jsr-embed");
        fs::write(&embed, include_str!("data/speech_model.py")).unwrap();
        personal_support::runnable::make_runnable(&embed, 0o700);
        Self { home, programs }
    }

    /// Put empty files with the model's sizes in its place, noted as checked.
    fn take_the_model(&self) {
        let check = self.home.jsr(&["models", "check", "granite-speech-5"]);
        assert_eq!(check.status.code(), Some(1));
        let listing = self.home.json(&["models", "--json"]);
        let models = listing["models"].as_array().unwrap();
        let entry = models.iter().find(|m| m["name"] == "granite-speech-5");
        let entry = entry.unwrap();
        let stamps: Vec<_> = entry["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                let made = fs::File::create(file["path"].as_str().unwrap()).unwrap();
                made.set_len(file["size"].as_u64().unwrap()).unwrap();
                let at = made.metadata().unwrap().modified().unwrap();
                let at = at.duration_since(std::time::UNIX_EPOCH).unwrap();
                json!({"size": file["size"], "modified": [at.as_secs(), at.subsec_nanos()]})
            })
            .collect();
        let note = json!({"form": 1, "digest": entry["digest"],
            "result": {"state": "usable", "files": stamps}});
        let path = self.home.places.models.join("granite-speech-5.json");
        fs::write(path, note.to_string()).unwrap();
    }

    fn jsr(&self, args: &[&str]) -> String {
        let template = self.home.command(&[]);
        let mut command = Command::new(self.programs.join("jsr"));
        command
            .envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C")
            .args(args);
        success(command.output().unwrap(), args)
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.jsr(args)).unwrap()
    }

    /// Minutes the model was asked about, by their number in `SAID`.
    fn asked(&self) -> String {
        let asked = fs::read_to_string(self.programs.join("asked")).unwrap_or_default();
        asked.split_whitespace().collect()
    }

    fn waiting(&self) -> Option<u64> {
        self.json(&["state", "--json"])["files"]["waiting"]["sounds"].as_u64()
    }

    fn hits(&self, words: &str) -> Vec<Value> {
        self.json(&["search", "mine", words, "--all", "--locations", "--json"])["hits"]
            .as_array()
            .unwrap()
            .clone()
    }
}

/// A WAV file; each number names a line of `SAID`, a minute each.
fn recording(path: &Path, minutes: &[i16]) {
    let samples: Vec<u8> = minutes
        .iter()
        .flat_map(|&n| [1000 + n, -1000].repeat(30 * 16_000))
        .flat_map(i16::to_le_bytes)
        .collect();
    let size = samples.len() as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(16_000u32.to_le_bytes());
    out.extend(32_000u32.to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples);
    fs::write(path, out).unwrap();
}

/// The same as an AIFF file, which the decoders of `packed` read.
fn other_recording(path: &Path, minutes: &[i16]) {
    recording(path, minutes);
    let wav = fs::read(path).unwrap();
    let sound: Vec<u8> = wav[44..].chunks(2).flat_map(|v| [v[1], v[0]]).collect();
    let mut out = b"FORM".to_vec();
    out.extend((46 + sound.len() as u32).to_be_bytes());
    out.extend(b"AIFFCOMM\0\0\0\x12\0\x01");
    out.extend((sound.len() as u32 / 2).to_be_bytes());
    // Sixteen bits, and 16,000 as a number of eighty bits.
    out.extend(b"\0\x10\x40\x0c\xfa\0\0\0\0\0\0\0SSND");
    out.extend((8 + sound.len() as u32).to_be_bytes());
    out.extend([0; 8]);
    out.extend(sound);
    fs::write(path, out).unwrap();
}

#[test]
fn a_recording_is_found_by_its_words_and_names_the_minute() {
    let kit = Kit::new();
    let folder = kit.home.folder("things");
    recording(&folder.join("take-7.wav"), &[0, 1, 2]);
    fs::write(
        folder.join("notes.txt"),
        "The greenhouse was built in 1950.",
    )
    .unwrap();
    kit.jsr(&["folders", "add", name(&folder)]);

    // Nobody asked for the model: a recording is its name, and nothing waits.
    kit.jsr(&["run"]);
    assert_eq!(kit.hits("mirabellen").len(), 0);
    assert_eq!(kit.hits("take-7").len(), 1);
    assert_eq!((kit.asked().as_str(), kit.waiting()), ("", None));

    // A light run listens to nothing and says what waits.
    kit.take_the_model();
    kit.jsr(&["run", "--light"]);
    assert_eq!((kit.asked().as_str(), kit.waiting()), ("", Some(1)));
    assert!(
        kit.jsr(&["state"])
            .contains("Recordings waiting to be heard 1\n")
    );

    kit.jsr(&["run"]);
    assert_eq!((kit.asked().as_str(), kit.waiting()), ("021", None));
    let hits = kit.hits("mirabellen");
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0]["path"], "take-7.wav");
    assert_eq!(hits[0]["kind"], "sound");
    assert!(hits[0].to_string().contains(r#""minute":2"#), "{hits:?}");
    let shown = kit.jsr(&["search", "mine", "greenhouse roof"]);
    assert!(shown.contains("at 1:00 "), "{shown}");
    assert_eq!(kit.hits("greenhouse").len(), 2);

    // Copied and renamed it needs no listening, and nothing is heard twice.
    fs::copy(folder.join("take-7.wav"), folder.join("copy.wav")).unwrap();
    fs::rename(folder.join("take-7.wav"), folder.join("meeting.wav")).unwrap();
    kit.jsr(&["run"]);
    kit.jsr(&["run"]);
    assert_eq!(kit.asked(), "021");
    let hits = kit.hits("mirabellen");
    let mut paths: Vec<_> = hits.iter().map(|hit| hit["path"].as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, [Some("copy.wav"), Some("meeting.wav")]);
    kit.jsr(&["check", "mine"]);
}

#[test]
fn a_recording_that_is_no_wav_file_is_heard_by_the_program_itself() {
    let kit = Kit::new();
    let folder = kit.home.folder("things");
    other_recording(&folder.join("take-8.aiff"), &[0, 1, 2]);
    // One that is damaged does not stand in its way.
    fs::write(folder.join("broken.mp3"), "no recording at all").unwrap();
    kit.jsr(&["folders", "add", name(&folder)]);
    kit.take_the_model();
    kit.jsr(&["run"]);
    assert_eq!((kit.asked().as_str(), kit.waiting()), ("021", None));
    let hits = kit.hits("mirabellen");
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].to_string().contains(r#""minute":2"#), "{hits:?}");
}

/// Speech written without spaces comes as one word, longer than a record's words.
#[test]
fn a_very_long_word_is_kept_in_pieces_and_the_run_goes_on() {
    let kit = Kit::new();
    let folder = kit.home.folder("things");
    let said = format!("{} drei Quitten reif\n", "庭の温室".repeat(40));
    fs::write(kit.programs.join("said"), said).unwrap();
    recording(&folder.join("take-7.wav"), &[0]);
    kit.jsr(&["folders", "add", name(&folder)]);
    kit.take_the_model();
    kit.jsr(&["run"]);
    assert_eq!((kit.asked().as_str(), kit.waiting()), ("0", None));
    assert_eq!(kit.hits("Quitten").len(), 1);
    assert_eq!(kit.hits("温室").len(), 1);
    kit.jsr(&["check", "mine"]);
}

/// The helper that reads the file says what it is; nothing else reads it.
#[test]
fn the_helper_gives_one_minute_of_a_recording() {
    let kit = Kit::new();
    let path = kit.home.root.join("a.wav");
    recording(&path, &[0, 1]);
    let ask = |minute: &str| {
        let output = kit
            .home
            .command(&["helper", "sound", minute, "ms=20000"])
            .stdin(fs::File::open(&path).unwrap())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        output.stdout
    };
    let second = ask("minute=1");
    assert_eq!(second.len(), 1 + 60 * 16_000 * 2);
    assert_eq!(
        &second[..5],
        [&b"S"[..], &1001i16.to_le_bytes(), &(-1000i16).to_le_bytes()].concat()
    );
    assert_eq!(ask("minute=2"), b"S");
    other_recording(&path, &[0, 1]);
    assert_eq!((ask("minute=1"), ask("minute=2")), (second, b"S".to_vec()));
    for (file, kind) in [
        (&include_bytes!("../../listen/src/sounds/mp3.mp3")[..], b'S'),
        (include_bytes!("../../listen/src/sounds/opus.opus"), b'S'),
        (include_bytes!("../../listen/src/sounds/vorbis.ogg"), b'S'),
        (include_bytes!("../../listen/src/sounds/flac.flac"), b'S'),
        (include_bytes!("../../listen/src/sounds/aac.m4a"), b'P'),
        (include_bytes!("../../listen/src/sounds/old.wma"), b'O'),
        (b"this is no recording", b'D'),
    ] {
        fs::write(&path, file).unwrap();
        let said = ask("minute=1");
        assert_eq!(said[0], kind);
        assert!(
            !b"SP".contains(&kind) || said.len() > 60_000,
            "{}",
            said.len()
        );
    }
    fs::write(&path, b"RIFFxxxxWAVE").unwrap();
    assert_eq!(ask("minute=0")[0], b'B');
    for args in [&["helper", "sound"][..], &["helper", "sound", "minute=x"]] {
        let output = kit.home.jsr(args);
        assert_ne!(output.status.code(), Some(0), "{args:?}");
    }
}
