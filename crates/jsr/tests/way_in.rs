//! Step 6, part 6a: the library and the promised commands (W1 to W9). The example program
//! (crates/jsr/examples/library.rs) calls the library directly; the commands format the same
//! values. Recorded answers of each promised form lie in tests/forms/.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use jsr_api::{Mode, Request, SearchIndex, SearchSession, search};
use personal_support::{Home, lines, name};
use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::Write,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const LONG_BYTES: usize = 3_000_000;

fn programs() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_jsr")).parent().unwrap()
}

fn library() -> PathBuf {
    let program = programs().join("examples/library");
    assert!(
        program.is_file(),
        "{program:?}: the example is built with the package's tests (cargo test -p jsr)"
    );
    program
}

/// A home with one chosen folder: a text, an empty file, a picture that serves no text, a
/// file whose name is not text, and one line of 3,000,000 bytes; read by a light run.
struct Fixture {
    home: Home,
    docs: PathBuf,
    long: String,
}

fn fixture() -> Fixture {
    let home = Home::new();
    let docs = home.folder("docs");
    fs::write(docs.join("a.txt"), "alpha one\nbeta two\nalpha three\n").unwrap();
    fs::write(docs.join("empty.txt"), "").unwrap();
    fs::write(docs.join("pic.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    fs::write(docs.join(OsStr::from_bytes(b"bad\xff.txt")), "alpha name\n").unwrap();
    let mut long = String::new();
    while long.len() < LONG_BYTES - 16 {
        long.push_str("word é漢 ");
    }
    while long.len() < LONG_BYTES {
        long.push('x');
    }
    fs::write(docs.join("long.txt"), &long).unwrap();
    home.ok(&["folders", "add", name(&docs)]);
    home.ok(&["run", "--light"]);
    Fixture { home, docs, long }
}

impl Fixture {
    /// `program` with this home's places, given `input` on standard input.
    fn call(&self, program: &Path, args: &[&OsStr], input: &[u8]) -> Output {
        let template = self.home.command(&[]);
        let mut command = Command::new(program);
        for (key, value) in template.get_envs() {
            if let Some(value) = value {
                command.env(key, value);
            }
        }
        let mut child = command
            .env("ORT_DISABLE_TELEMETRY", "1")
            .current_dir(&self.home.root)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    }

    fn jsr(&self, args: &[&str], input: &[u8]) -> Output {
        let args: Vec<_> = args.iter().map(OsStr::new).collect();
        self.call(Path::new(env!("CARGO_BIN_EXE_jsr")), &args, input)
    }

    /// The example program's call, with `given` as its JSON argument.
    fn example(&self, call: &str, given: Option<Value>, input: &[u8]) -> Output {
        let given = given.map(|given| OsString::from(given.to_string()));
        let mut args = vec![programs().as_os_str(), OsStr::new(call)];
        args.extend(given.as_deref());
        self.call(&library(), &args, input)
    }

    fn docs(&self) -> &str {
        name(&self.docs)
    }
}

fn one_object(output: &Output) -> Value {
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    assert_eq!(text.lines().count(), 1, "{output:?}");
    let value: Value = serde_json::from_str(&text).unwrap();
    assert!(value.is_object(), "{text}");
    value
}

fn without(mut value: Value, fields: &[&str]) -> Value {
    for field in fields {
        value.as_object_mut().unwrap().remove(*field);
    }
    value
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn the_example_gets_the_values_the_commands_print() {
    let f = fixture();
    let docs = f.docs();

    // Search, one question: the hits on standard output, the metadata as the last line of
    // standard error.
    let one = f.jsr(&["search", "mine", "alpha", "--json"], b"");
    assert!(one.status.success(), "{one:?}");
    let hits = lines(&String::from_utf8(one.stdout).unwrap());
    let error = String::from_utf8(one.stderr).unwrap();
    let metadata: Value = serde_json::from_str(error.lines().last().unwrap()).unwrap();
    let called = one_object(&f.example("search", None, b"alpha\n"));
    assert!(hits.len() >= 2);
    assert_eq!(called["hits"], json!(hits));
    assert_eq!(without(called, &["query", "hits"]), metadata);

    // Search, many questions.
    let questions = b"alpha\nbeta\nnothing-matches-this\n";
    let batch = f.jsr(&["search", "mine", "-", "--json"], questions);
    assert!(batch.status.success(), "{batch:?}");
    let called = f.example("search", Some(json!({})), questions);
    let batch: Vec<_> = lines(&String::from_utf8(batch.stdout).unwrap())
        .into_iter()
        .map(|line| without(line, &["ms"]))
        .collect();
    assert_eq!(batch.len(), 3);
    assert_eq!(batch, lines(&String::from_utf8(called.stdout).unwrap()));

    // Read, in each of its forms.
    let bad = hex(b"bad\xff.txt");
    let docs_hex = hex(docs.as_bytes());
    let reads: Vec<(Vec<&str>, Value)> = vec![
        (
            vec![docs, "a.txt"],
            json!({"folder": docs, "path": "a.txt"}),
        ),
        (
            vec!["a.txt", "--around", "2"],
            json!({"path": "a.txt", "around": 2}),
        ),
        (
            vec![docs, "a.txt", "--lines", "2:3"],
            json!({"folder": docs, "path": "a.txt", "lines": [2, 3]}),
        ),
        (
            vec!["long.txt", "--from-byte", "1000000"],
            json!({"path": "long.txt", "from_byte": 1_000_000}),
        ),
        (
            vec!["--hex", &docs_hex, &bad],
            json!({"hex": true, "folder": docs_hex, "path": bad}),
        ),
        (vec!["empty.txt"], json!({"path": "empty.txt"})),
        (vec!["pic.png"], json!({"path": "pic.png"})),
        (vec!["nothing.txt"], json!({"path": "nothing.txt"})),
    ];
    let compare = |args: &[&str], given: &Value| {
        let mut command = vec!["text", "mine"];
        command.extend(args);
        command.push("--json");
        let shown = f.jsr(&command, b"");
        let called = f.example("read", Some(given.clone()), b"");
        let answer = one_object(&shown);
        assert_eq!(answer, one_object(&called), "{args:?}");
        if answer.get("error").is_some() {
            assert_eq!(shown.status.code(), called.status.code(), "{args:?}");
        }
        answer
    };
    for (args, given) in &reads {
        compare(args, given);
    }
    let read = compare(&["a.txt"], &json!({"path": "a.txt"}));
    assert_eq!(read["text"], "alpha one\nbeta two\nalpha three\n");
    let empty = compare(&["empty.txt"], &json!({"path": "empty.txt"}));
    assert_eq!(
        (&empty["text"], &empty["no_text"]),
        (&json!(""), &Value::Null)
    );
    let picture = compare(&["pic.png"], &json!({"path": "pic.png"}));
    assert_eq!(picture["text"], Value::Null);
    assert_eq!(picture["no_text"], "failed invalid PNG header");
    let named = compare(
        &["--hex", &docs_hex, &bad],
        &json!({"hex": true, "folder": docs_hex, "path": bad}),
    );
    assert_eq!(
        (&named["path_hex"], &named["text"]),
        (&json!(bad), &json!("alpha name\n"))
    );

    // State, settings and the chosen folders.
    let state = |output: Output| without(one_object(&output), &["at"]);
    assert_eq!(
        state(f.jsr(&["state", "--json"], b"")),
        state(f.example("state", None, b""))
    );
    assert_eq!(
        one_object(&f.jsr(&["settings", "--json"], b"")),
        one_object(&f.example("settings", None, b""))
    );
    assert_eq!(
        one_object(&f.jsr(&["folders", "--json"], b"")),
        one_object(&f.example("folders", None, b""))
    );
    let changed = one_object(&f.example("change", Some(json!({"pace": "full"})), b""));
    assert_eq!(changed["work"]["pace"], "full");
    assert_eq!(changed, one_object(&f.jsr(&["settings", "--json"], b"")));

    // A hit's version, after the file changed and after it left (W6b).
    let version = read["version"].as_str().unwrap().to_owned();
    fs::write(f.docs.join("a.txt"), "alpha one\nbeta changed\n").unwrap();
    f.home.ok(&["run", "--light"]);
    let given = json!({"path": "a.txt", "version": version});
    let changed = compare(&["a.txt", "--version", &version], &given);
    assert_eq!(changed["changed_since"], true);
    assert_eq!(changed["text"], "alpha one\nbeta changed\n");
    let current = changed["version"].as_str().unwrap().to_owned();
    let same = compare(
        &["a.txt", "--version", &current],
        &json!({"path": "a.txt", "version": current}),
    );
    assert_eq!(same["changed_since"], false);
    fs::remove_file(f.docs.join("a.txt")).unwrap();
    f.home.ok(&["run", "--light"]);
    let gone = compare(&["a.txt", "--version", &version], &given);
    assert_eq!(gone["error"]["kind"], "gone");
}

#[test]
fn a_long_line_is_read_to_its_end_in_pieces() {
    let f = fixture();
    let mut args = vec![
        "text".to_owned(),
        "mine".to_owned(),
        f.docs().to_owned(),
        "long.txt".to_owned(),
        "--json".to_owned(),
    ];
    let mut joined = String::new();
    let mut pieces = 0;
    loop {
        let args_text: Vec<_> = args.iter().map(String::as_str).collect();
        let output = f.jsr(&args_text, b"");
        assert!(output.status.success(), "{output:?}");
        let piece = one_object(&output);
        let text = piece["text"].as_str().unwrap();
        assert!(text.len() <= 1_000_000);
        assert_eq!(
            (piece["from"].as_u64(), piece["total"].as_u64()),
            (Some(1), Some(1))
        );
        joined.push_str(text);
        pieces += 1;
        let next = &piece["next"];
        assert_eq!(piece["clipped"], !next.is_null());
        if next.is_null() {
            break;
        }
        args.truncate(5);
        args.extend([
            "--lines".to_owned(),
            format!("{}:1", next["line"]),
            "--from-byte".to_owned(),
            next["byte"].to_string(),
        ]);
    }
    assert_eq!(pieces, 3);
    assert!(joined == f.long, "the pieces differ from the file's text");
}

#[test]
fn a_read_never_opens_the_persons_file() {
    let f = fixture();
    // Nothing of the folder can be opened now; the stored text is read all the same.
    fs::set_permissions(&f.docs, fs::Permissions::from_mode(0o000)).unwrap();
    let output = f.jsr(&["text", "mine", f.docs(), "a.txt", "--json"], b"");
    let plain = f.jsr(&["text", "mine", f.docs(), "a.txt"], b"");
    fs::set_permissions(&f.docs, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        one_object(&output)["text"],
        "alpha one\nbeta two\nalpha three\n"
    );
    assert_eq!(plain.stdout, b"alpha one\nbeta two\nalpha three\n");
}

#[test]
fn the_read_form_and_its_errors_are_one_object_per_line() {
    let f = fixture();
    let docs = f.docs();
    let answer = f.jsr(&["text", "mine", docs, "a.txt", "--json"], b"");
    assert_eq!(answer.status.code(), Some(0));
    assert!(one_object(&answer).get("error").is_none());
    let no_text = f.jsr(&["text", "mine", "pic.png", "--json"], b"");
    assert_eq!(no_text.status.code(), Some(5));
    assert!(one_object(&no_text).get("error").is_none());
    for (args, kind, status) in [
        (vec!["nothing.txt"], "no-such-file", 1),
        (vec!["/nowhere", "a.txt"], "no-such-folder", 64),
        (vec!["nothing.txt", "--version", "00"], "gone", 1),
        (vec!["a.txt", "--from-byte", "99"], "usage", 64),
        (vec!["../a.txt"], "usage", 64),
        (vec!["--hex", "zz"], "usage", 64),
    ] {
        let mut command = vec!["text", "mine", "--json"];
        command.extend(&args);
        let output = f.jsr(&command, b"");
        assert_eq!(output.status.code(), Some(status), "{args:?}: {output:?}");
        let error = one_object(&output);
        assert_eq!(error.as_object().unwrap().len(), 1, "{error}");
        assert_eq!(error["error"]["kind"], kind, "{args:?}");
        assert!(!error["error"]["message"].as_str().unwrap().contains('\n'));
    }
    // Plain text is as before: an unknown folder's refusal still names the next step.
    let plain = f.jsr(&["text", "mine", "/nowhere", "a.txt"], b"");
    assert_eq!(plain.status.code(), Some(64));
    assert!(plain.stdout.is_empty());
    assert!(
        String::from_utf8(plain.stderr)
            .unwrap()
            .contains("\nRecorded folders:")
    );
}

#[test]
fn a_batch_answers_every_question_and_an_error_is_its_own_line() {
    let f = fixture();
    let output = f.jsr(&["search", "mine", "-", "--json"], b"alpha\n\xff\nbeta\n");
    // A question that is not text failed the batch before as well; its status is kept.
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let answers = lines(&String::from_utf8(output.stdout).unwrap());
    assert_eq!(answers.len(), 3, "{answers:?}");
    for (answer, query) in [(&answers[0], "alpha"), (&answers[2], "beta")] {
        assert_eq!(answer["query"], query);
        assert!(
            answer["hits"]
                .as_array()
                .is_some_and(|hits| !hits.is_empty())
        );
        assert!(answer.get("error").is_none());
    }
    let error = answers[1].as_object().unwrap();
    assert_eq!(
        error.keys().collect::<Vec<_>>(),
        ["error", "query_hex"],
        "{error:?}"
    );
    assert_eq!(error["query_hex"], "ff");
    assert_eq!(error["error"]["kind"], "failed");

    // An index that cannot be opened ends the batch at once: its error is the only line.
    let damaged = f.home.root.join("damaged");
    fs::create_dir(&damaged).unwrap();
    for entry in fs::read_dir(f.home.index()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), damaged.join(entry.file_name())).unwrap();
    }
    for entry in fs::read_dir(&damaged).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().as_bytes().starts_with(b"commit-") {
            let mut bytes = fs::read(&path).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle] ^= 0xff;
            fs::write(&path, bytes).unwrap();
        }
    }
    // A damaged index can be rejected before the parent gets to write.
    // Queue both questions first so the check is independent of scheduling.
    let (input, mut feed) = std::io::pipe().unwrap();
    feed.write_all(b"alpha\nbeta\n").unwrap();
    drop(feed);
    let output = f
        .home
        .command(&["search", name(&damaged), "-", "--json"])
        .env("ORT_DISABLE_TELEMETRY", "1")
        .stdin(input)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = one_object(&output);
    assert_eq!(error["error"]["kind"], "damaged", "{error}");
}

/// Whether `fresh` keeps every field of `recorded` with its type; null is either.
fn same_shape(at: &str, recorded: &Value, fresh: &Value) -> Result<(), String> {
    // Objects whose keys are data (outcome words, reasons), not promised field names.
    const OPEN: [&str; 3] = ["not_covered", "failed_last_try", "failed"];
    match (recorded, fresh) {
        (Value::Null, _) | (_, Value::Null) => Ok(()),
        (Value::Object(recorded), Value::Object(fresh)) => {
            if OPEN.iter().any(|open| at.ends_with(&format!(".{open}"))) {
                return Ok(());
            }
            for (key, value) in recorded {
                let field = format!("{at}.{key}");
                let fresh = fresh
                    .get(key)
                    .ok_or_else(|| format!("{field} is missing"))?;
                same_shape(&field, value, fresh)?;
            }
            Ok(())
        }
        (Value::Array(recorded), Value::Array(fresh)) => match (recorded.first(), fresh.first()) {
            (Some(recorded), Some(fresh)) => same_shape(&format!("{at}[]"), recorded, fresh),
            _ => Ok(()),
        },
        (Value::Bool(_), Value::Bool(_))
        | (Value::Number(_), Value::Number(_))
        | (Value::String(_), Value::String(_)) => Ok(()),
        _ => Err(format!("{at}: {recorded} became {fresh}")),
    }
}

fn shorten(value: &mut Value) {
    match value {
        Value::String(text) if text.len() > 200 => {
            *text = format!("{}…", &text[..text.floor_char_boundary(200)]);
        }
        Value::Array(values) => values.iter_mut().for_each(shorten),
        Value::Object(fields) => fields.values_mut().for_each(shorten),
        _ => {}
    }
}

#[test]
fn recorded_answers_keep_their_promised_fields() {
    let f = fixture();
    let docs = f.docs();
    let one = f.jsr(&["search", "mine", "alpha", "--json"], b"");
    let metadata = String::from_utf8(one.stderr).unwrap();
    let text = |args: &[&str]| {
        let mut command = vec!["text", "mine"];
        command.extend(args);
        command.push("--json");
        one_object(&f.jsr(&command, b""))
    };
    let batch = |input: &[u8]| {
        lines(&String::from_utf8(f.jsr(&["search", "mine", "-", "--json"], input).stdout).unwrap())
    };
    let fresh = [
        (
            "search-one",
            json!({
                "hits": lines(&String::from_utf8(one.stdout).unwrap()),
                "metadata": serde_json::from_str::<Value>(metadata.lines().last().unwrap()).unwrap(),
            }),
        ),
        ("search-many", batch(b"alpha\n")[0].clone()),
        ("read", text(&[docs, "a.txt", "--version", "00"])),
        ("read-cut", text(&["long.txt", "--lines", "1:1"])),
        ("read-no-text", text(&["pic.png"])),
        ("error-search", batch(b"\xff\n")[0].clone()),
        ("error-read", text(&["nothing.txt"])),
        ("state", one_object(&f.jsr(&["state", "--json"], b""))),
    ];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/forms");
    let root = name(&f.home.root).to_owned();
    for (form, value) in &fresh {
        let file = folder.join(format!("{form}.json"));
        if std::env::var_os("JSR_RECORD_FORMS").is_some() {
            // Recorded from this program's output, with the temporary root put away and long
            // texts shortened: only names and types are compared.
            let mut value = value.clone();
            shorten(&mut value);
            let text = serde_json::to_string_pretty(&value)
                .unwrap()
                .replace(&root, "/home/ada");
            fs::write(&file, text + "\n").unwrap();
            continue;
        }
        let recorded: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        if let Err(change) = same_shape(form, &recorded, value) {
            panic!("{form}: {change}");
        }
    }
    let read = &fresh[2].1;
    assert_eq!(read["changed_since"], true);
    assert_eq!(fresh[3].1["clipped"], true);
}

/// A caller that stays keeps one index across portions: a later portion comes from the
/// first portion's commit, whatever was committed meanwhile (W4).
#[test]
fn a_kept_index_answers_further_portions_from_its_first_commit() {
    let home = Home::new();
    let docs = home.folder("docs");
    for n in 0..3 {
        fs::write(docs.join(format!("{n}.txt")), "alpha\n").unwrap();
    }
    let ix = home.root.join("ix");
    let jsr = |args: &[&OsStr]| {
        let output = Command::new(env!("CARGO_BIN_EXE_jsr"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    jsr(&[OsStr::new("index"), docs.as_os_str(), ix.as_os_str()]);
    let index = SearchIndex::open(&ix).unwrap();
    let mut session = SearchSession::default();
    let mut request = Request::new("alpha");
    request.mode = Some(Mode::Words);
    request.n = 1;
    let first = search(&index, &request, &mut session).unwrap();
    let commit = first.metadata.commit;
    assert_eq!((first.metadata.count, first.metadata.more), (3, true));

    for n in 3..6 {
        fs::write(docs.join(format!("{n}.txt")), "alpha\n").unwrap();
    }
    fs::remove_file(docs.join("0.txt")).unwrap();
    jsr(&[OsStr::new("update"), ix.as_os_str()]);
    // What only the kept index holds stays: forget says so with 4.
    let forget = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args([OsStr::new("forget"), ix.as_os_str()])
        .output()
        .unwrap();
    assert!(matches!(forget.status.code(), Some(0 | 4)), "{forget:?}");

    request.from = 1;
    request.n = 2;
    request.at = Some(first.metadata.at.clone());
    let later = search(&index, &request, &mut session).unwrap();
    assert_eq!((later.metadata.commit, later.metadata.count), (commit, 3));
    let paths: Vec<_> = first
        .hits
        .iter()
        .chain(&later.hits)
        .map(|hit| hit.file.path.clone())
        .collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(sorted, ["0.txt", "1.txt", "2.txt"], "{paths:?}");

    // A newly opened index is at the newer commit, where the old portion is refused (S17).
    let newer = SearchIndex::open(&ix).unwrap();
    assert!(search(&newer, &request, &mut session).is_err());
}
