//! Bounded helper framing and the process boundary. No reader dependency.
use crate::{Bounds, Result, damage, plant, usage};
use jsr_record::{Key, Part, Record};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub mod stream;

#[cfg(feature = "planted")]
pub fn helper_log() -> Option<&'static File> {
    static LOG: std::sync::OnceLock<Option<File>> = std::sync::OnceLock::new();
    LOG.get_or_init(|| {
        std::env::var_os("JSR_HELPER_LOG").and_then(|path| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
        })
    })
    .as_ref()
}

#[cfg(feature = "planted")]
pub fn log_helper(args: std::fmt::Arguments<'_>) {
    use std::io::Write;
    if let Some(mut log) = helper_log() {
        // Preopened before a reader admits document bytes. One write per complete line.
        let _ = log.write_all(format!("{args}\n").as_bytes());
    }
}

/// The exit status by which a helper says that it could not get the file's bytes (an error of
/// reading, not of the content); a short reason is its output. `EX_IOERR` of sysexits.h.
pub const UNREAD: u8 = 74;
/// The most characters of a reader's reason that are kept.
const REASON_CHARS: usize = 200;
/// Who reads a file's content for the engine. The product starts a helper process; a test puts
/// its own reader in its place and learns, by the two notices, where the run is.
pub trait Readers: Send + Sync {
    fn read(
        &self,
        path: &[u8],
        file: &mut File,
        kind: &str,
        bounds: &Bounds,
    ) -> Result<HelperResult>;
    /// A result is where the run takes it from.
    fn delivered(&self, _path: &[u8]) {}
    /// The run is about to wait for a result, with this many readings started and not taken.
    fn waiting(&self, _in_flight: usize) {}
}
/// The helper command: one process per file.
pub struct HelperCommand(pub Vec<std::ffi::OsString>);
impl Readers for HelperCommand {
    fn read(&self, _: &[u8], file: &mut File, kind: &str, bounds: &Bounds) -> Result<HelperResult> {
        run(file, kind, &self.0, bounds)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub parts: Vec<(String, Vec<u8>)>,
}
impl Answer {
    pub fn outcome(&self) -> Result<&str> {
        self.string("outcome")?
            .ok_or_else(|| damage("helper has no outcome"))
    }
    pub fn string(&self, name: &str) -> Result<Option<&str>> {
        self.parts
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| std::str::from_utf8(b).map_err(|_| damage("helper text is not UTF-8")))
            .transpose()
    }
    pub fn text(&self) -> Result<&str> {
        Ok(self.string("text")?.unwrap_or(""))
    }
    pub fn title(&self) -> Result<Option<&str>> {
        self.string("field-title")
    }
    pub fn encode_record(
        &self,
        fingerprint: [u8; 32],
        maker: &str,
        bounds: &Bounds,
    ) -> Result<Vec<u8>> {
        self.encode_reading(fingerprint, maker, bounds, None)
    }
    pub(super) fn encode_reading(
        &self,
        fingerprint: [u8; 32],
        maker: &str,
        bounds: &Bounds,
        relist: Option<&str>,
    ) -> Result<Vec<u8>> {
        let parts: Vec<_> = self
            .parts
            .iter()
            .filter(|(name, _)| name != "bounds")
            .map(|(name, bytes)| Part { name, bytes })
            .collect();
        let key_bounds = self.record_bounds(bounds, maker, relist)?;
        Ok(jsr_record::encode(
            &Key {
                fingerprint,
                kind: "text",
                form: 1,
                given: b"",
                maker: maker.as_bytes(),
                bounds: key_bounds.as_bytes(),
            },
            &parts,
        )?)
    }
    fn record_bounds(&self, bounds: &Bounds, maker: &str, relist: Option<&str>) -> Result<String> {
        let mut pairs: std::collections::BTreeMap<String, String> = bounds
            .key()
            .split(';')
            .filter_map(|p| p.split_once('='))
            .map(|(n, v)| (n.into(), v.into()))
            .collect();
        if let Some(extra) = self.string("bounds")? {
            let mut previous = "";
            for p in extra.split(';').filter(|s| !s.is_empty()) {
                let (n, v) = p.split_once('=').ok_or_else(|| damage("reader bound"))?;
                // A helper may repeat a program bound only at the exact dispatched value.
                // Container cuts carry chars/file-bytes explicitly, so their wire cuts are self-contained.
                let reader = maker.split([' ', ':']).next();
                let repeated = (n == "chars"
                    && matches!(
                        reader,
                        Some(
                            "html" | "epub" | "rtf" | "odt" | "ods" | "odp" | "doc" | "xls" | "ppt"
                        )
                    ))
                    || (matches!(n, "chars" | "file-bytes")
                        && matches!(reader, Some("mail" | "mbox" | "pst" | "zip" | "msg")))
                    || (n == "file-bytes"
                        && matches!(
                            reader,
                            Some(
                                "doc"
                                    | "xls"
                                    | "ppt"
                                    | "docx"
                                    | "xlsx"
                                    | "pptx"
                                    | "odt"
                                    | "ods"
                                    | "odp"
                            )
                        ));
                if repeated
                    && pairs.get(n).is_some_and(|expected| {
                        expected == v || plant("web-helper-chars-unchecked")
                    })
                {
                    if n <= previous {
                        return Err(damage("reader bound order"));
                    }
                    previous = n;
                    continue;
                }
                if n <= previous
                    || n.ends_with("-scan-retries")
                    || !plant("helper-reader-bound-unowned")
                        && !n.starts_with(&format!(
                            "{}-",
                            maker.split([' ', ':']).next().unwrap_or(maker)
                        ))
                    || pairs.insert(n.into(), v.into()).is_some()
                {
                    return Err(damage("reader bound name"));
                }
                previous = n;
            }
        }
        if let Some(kind) = relist {
            // Engine-owned. A helper cannot claim the retry or overwrite
            // the immutable reading that was refused by the drawing helper.
            pairs.insert(format!("{kind}-scan-retries"), "1".into());
        }
        Ok(pairs
            .into_iter()
            .map(|(n, v)| format!("{n}={v}"))
            .collect::<Vec<_>>()
            .join(";"))
    }
    pub fn wire(&self) -> Result<Vec<u8>> {
        let mut b = Vec::new();
        for (n, v) in &self.parts {
            let len = u8::try_from(n.len()).map_err(|_| usage("part name"))?;
            b.push(len);
            b.extend(n.as_bytes());
            b.extend((v.len() as u64).to_le_bytes());
            b.extend(v);
        }
        Ok(b)
    }
    /// The helper's answer, checked. One that fails only its evidence check (the part's bound,
    /// UTF-8, or `Evidence::parse` against its text) is kept without that part.
    pub fn parse(kind: &str, b: &[u8], bounds: &Bounds) -> Result<Self> {
        if b.len() > bounds.output_bytes()? {
            return Err(damage("helper output bound"));
        }
        let mut d = crate::model::Decoder(b);
        let mut parts = Vec::new();
        let mut previous = String::new();
        while !d.0.is_empty() {
            if parts.len() == 64 {
                return Err(damage("extra helper part"));
            }
            let n = usize::from(d.take(1)?[0]);
            if n == 0 || n > 64 {
                return Err(damage("helper part name"));
            }
            let name = std::str::from_utf8(d.take(n)?)
                .map_err(|_| damage("helper part name"))?
                .to_owned();
            // Any part the lasting form knows: the outcome, the text, notes and fields.
            let closed = plant("helper-fields-closed")
                && !["field-title", "notes", "outcome", "text"].contains(&name.as_str());
            if name <= previous || !(jsr_record::known_part(&name) || name == "bounds") || closed {
                return Err(damage("helper part order/name"));
            }
            previous = name.clone();
            let n = usize::try_from(d.n()?).map_err(|_| damage("helper part bound"))?;
            if name == "marks" && n > bounds.marks_bytes()? && !plant("helper-marks-unbounded") {
                return Err(damage("helper marks bound"));
            }
            // What the evidence part says is extra: one out of form is dropped (below), and the
            // text it came with is kept.
            if name == "evidence" && n > jsr_record::MAX_EVIDENCE_BYTES {
                d.take(n)?;
                continue;
            }
            // A mailbox's message map holds a line per mail, so it grows with the mailbox as
            // the marks do: it gets their bound, not the one mebibyte of other fields.
            if name == crate::messages::PART
                && n > bounds.marks_bytes()?
                && !plant("messages-map-bounded-as-metadata")
            {
                return Err(damage("helper message map bound"));
            }
            let metadata = !["text", "notes", "marks", "evidence", "outcome"]
                .contains(&name.as_str())
                && (name != crate::messages::PART || plant("messages-map-bounded-as-metadata"));
            if metadata && n > 1_048_576 {
                return Err(damage("helper metadata bound"));
            }
            let v = d.take(n)?.to_vec();
            if name == "evidence" && std::str::from_utf8(&v).is_err() {
                continue;
            }
            let s = std::str::from_utf8(&v).map_err(|_| damage("helper UTF-8"))?;
            if name == "text" && s.chars().count() > bounds.chars {
                return Err(damage("helper char bound"));
            }
            // The totals keep every reason: many files with long ones of their own must not
            // outgrow what the store holds in one row.
            if name == "outcome"
                && s.starts_with("failed ")
                && let Some((at, _)) = s.char_indices().nth(REASON_CHARS)
                && !plant("failure-reason-unbounded")
            {
                parts.push((name, format!("{}…", s[..at].trim_end()).into_bytes()));
                continue;
            }
            parts.push((name, v));
        }
        if plant("helper-loses-text-marks") {
            parts.retain(|(name, _)| name != "marks");
        }
        let mut a = Self { parts };
        let b = a.encode_record([0; 32], kind, bounds)?;
        let r = Record::read(&b, b.len(), None)?;
        let text = r.text().map_err(|e| damage(e.to_string()))?;
        if jsr_scans::container(kind)
            && !plant("attachments-unchecked")
            && (a.string("to-recognize")?.is_some() || a.string("field-attachments")?.is_some())
        {
            jsr_scans::attachments(&r).map_err(|e| damage(e.to_string()))?;
        }
        let sound = r
            .parts
            .iter()
            .find(|p| p.name == "evidence")
            .is_none_or(|e| {
                std::str::from_utf8(e.bytes).is_ok_and(|e| {
                    matches!(
                        jsr_record::Evidence::parse(e, text.unwrap_or("")),
                        Ok(Some(_))
                    )
                })
            });
        if !sound && !plant("helper-evidence-unchecked") {
            a.parts.retain(|(name, _)| name != "evidence");
        }
        Ok(a)
    }
    pub fn failed(outcome: &str) -> Self {
        Self {
            parts: vec![("outcome".into(), outcome.as_bytes().to_vec())],
        }
    }
}
#[derive(Debug)]
pub enum HelperResult {
    Answer(Answer),
    Died,
    Timeout,
    /// The file's bytes could not be read: a circumstance, with its reason.
    Unread(String),
}
/// The fresh helper launch/wait path. Output is capped before allocation can grow past its bound.
pub fn run(
    file: &mut File,
    kind: &str,
    command: &[std::ffi::OsString],
    bounds: &Bounds,
) -> Result<HelperResult> {
    let result = run_once(file, kind, command, bounds, false)?;
    // The optional catalogue must not turn a readable original into a
    // timeout or an allocation failure. Give the built-in native reader
    // its original limits, once, on the same descriptor under confinement.
    if jsr_scans::container(kind)
        && matches!(command, [_, role] if role == "helper")
        && !plant("attachments-no-native-fallback")
        && (matches!(result, HelperResult::Timeout | HelperResult::Died)
            || matches!(&result, HelperResult::Answer(a) if a.outcome()? == "over memory-bytes"))
    {
        return run_once(file, kind, command, bounds, true);
    }
    Ok(result)
}

fn run_once(
    file: &mut File,
    kind: &str,
    command: &[std::ffi::OsString],
    bounds: &Bounds,
    native_only: bool,
) -> Result<HelperResult> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| usage("no helper command"))?;
    let limit = output_limit(bounds)?;
    // Each helper's time counts from its own start.
    let started = if plant("helper-time-from-first") {
        static FIRST: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *FIRST.get_or_init(Instant::now)
    } else {
        Instant::now()
    };
    let duration = Duration::from_millis(bounds.ms);
    let deadline = started
        .checked_add(duration)
        .ok_or_else(|| usage("time bound too large"))?;
    file.seek(SeekFrom::Start(0))?;
    let mut command = jsr_sys::document_helper_command(program, args);
    command.arg(kind).args(bounds.arguments());
    if native_only {
        command.arg("native-only");
    }
    let mut child = match jsr_sys::spawn_reader(&mut command, Some(file.try_clone()?)) {
        Ok(child) => child,
        #[cfg(windows)]
        Err(why) if args == ["helper"] => return Ok(HelperResult::Unread(why.to_string())),
        Err(e) => return Err(e.into()),
    };
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| damage("helper stdout missing"))?;
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        let mut b = Vec::new();
        let r = stdout
            .take((limit as u64).saturating_add(1))
            .read_to_end(&mut b)
            .map(|_| b);
        let _ = tx.send(r);
    });
    let mut timed = false;
    let bytes: Option<Vec<u8>> =
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(bytes)) => Some(bytes),
            Ok(Err(error)) => {
                let _ = child.kill();
                child.wait()?;
                let _ = reader.join();
                return Err(error.into());
            }
            Err(_) => {
                timed = true;
                None
            }
        };
    let mut status = child.try_wait()?;
    if bytes.as_ref().is_some_and(|b| b.len() > limit) || timed {
        let _ = child.kill();
    }
    while status.is_none() {
        if Instant::now() >= deadline {
            timed = true;
            let _ = child.kill();
            break;
        }
        thread::sleep(Duration::from_millis(1));
        status = child.try_wait()?;
    }
    let status = match status {
        Some(s) => s,
        None => child.wait()?,
    };
    let _ = reader.join();
    if timed || status.code() == Some(124) {
        return Ok(HelperResult::Timeout);
    }
    if status.code() == Some(i32::from(UNREAD)) {
        let reason: String = String::from_utf8_lossy(bytes.as_deref().unwrap_or_default())
            .chars()
            .take(REASON_CHARS)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        return Ok(HelperResult::Unread(reason));
    }
    #[cfg(windows)]
    if args == ["helper"]
        && let Some(reason) = jsr_sys::reader_loader_failure(status)
    {
        return Ok(HelperResult::Unread(reason));
    }
    if !status.success() {
        return Ok(HelperResult::Died);
    }
    match bytes.and_then(|b| Answer::parse(kind, &b, bounds).ok()) {
        Some(mut answer) => {
            if plant("helper-drops-title") {
                answer.parts.retain(|(n, _)| n != "field-title");
            }
            Ok(HelperResult::Answer(answer))
        }
        None => Ok(HelperResult::Died),
    }
}

fn output_limit(bounds: &Bounds) -> Result<usize> {
    if plant("helper-answer-unbounded") {
        Ok(usize::MAX - 1)
    } else {
        bounds.output_bytes()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_long_reason_keeps_its_beginning_and_a_short_one_all() {
        let bounds = Bounds::default();
        let of = |reason: &str| {
            let wire = Answer::failed(&format!("failed {reason}")).wire().unwrap();
            let parsed = Answer::parse("docx", &wire, &bounds).unwrap();
            parsed.outcome().unwrap().to_owned()
        };
        assert_eq!(of("missing main part"), "failed missing main part");
        let edge = "é".repeat(REASON_CHARS - "failed ".len());
        assert_eq!(of(&edge), format!("failed {edge}"));
        assert_eq!(of(&format!("{edge}x")), format!("failed {edge}…"));
        assert_eq!(of(&"雪".repeat(300_000)).chars().count(), REASON_CHARS + 1);
    }

    #[test]
    fn reader_bounds_belong_to_dispatched_kind() -> Result<()> {
        let limits = Bounds::default();
        for reader in ["xlsx", "pptx"] {
            for prefix in [
                reader,
                "pdf",
                "docx",
                "unknown",
                if reader == "xlsx" { "pptx" } else { "xlsx" },
            ] {
                let own = prefix == reader;
                let answer = Answer {
                    parts: vec![
                        ("bounds".into(), format!("{prefix}-ratio=100").into_bytes()),
                        ("outcome".into(), b"full".to_vec()),
                        ("text".into(), b"body".to_vec()),
                    ],
                };
                assert_eq!(
                    answer
                        .encode_record([0; 32], &format!("{reader} 1"), &limits)
                        .is_ok(),
                    own
                );
                assert_eq!(Answer::parse(reader, &answer.wire()?, &limits).is_ok(), own);
            }
        }
        Ok(())
    }
    #[test]
    fn web_helper_chars_repeat_only_the_dispatched_budget() -> Result<()> {
        let limits = Bounds {
            chars: 1,
            ..Bounds::default()
        };
        for reader in ["html", "epub", "doc", "xls", "ppt"] {
            for (value, accepted) in [(1, true), (2, false)] {
                let answer = Answer {
                    parts: vec![
                        (
                            "bounds".into(),
                            format!("chars={value};{reader}-tokens=500000").into_bytes(),
                        ),
                        ("outcome".into(), b"cut chars".to_vec()),
                        ("text".into(), b"a".to_vec()),
                    ],
                };
                assert_eq!(
                    Answer::parse(reader, &answer.wire()?, &limits).is_ok(),
                    accepted
                );
            }
        }
        Ok(())
    }
    #[test]
    fn attachment_list_must_match_every_requested_page() -> Result<()> {
        let hash = "a".repeat(64);
        let valid = format!("{hash} pdf 3 receipt copy.pdf\n");
        for (row, pages, accepted) in [
            (valid.as_str(), "1\n", true),
            (valid.as_str(), "1\n2\n", false),
            (valid.as_str(), "2\n", false),
            ("bad picture 1 file.png\n", "1\n", false),
            (&format!("{hash} picture 0 file.png\n"), "1\n", false),
        ] {
            let answer = Answer {
                parts: vec![
                    ("field-attachments".into(), row.as_bytes().to_vec()),
                    ("outcome".into(), b"no-text".to_vec()),
                    ("to-recognize".into(), pages.as_bytes().to_vec()),
                ],
            };
            assert_eq!(
                Answer::parse("mail", &answer.wire()?, &Bounds::default()).is_ok(),
                accepted
            );
        }
        Ok(())
    }

    #[test]
    fn container_program_bounds_repeat_only_dispatched_values() -> Result<()> {
        let limits = Bounds::default();
        for reader in ["mail", "mbox", "zip", "msg"] {
            for (name, value) in [
                ("chars", limits.chars as u64),
                ("file-bytes", limits.file_bytes),
            ] {
                for (supplied, accepted) in [(value, true), (value + 1, false)] {
                    let answer = Answer {
                        parts: vec![
                            ("bounds".into(), format!("{name}={supplied}").into_bytes()),
                            ("outcome".into(), format!("cut {name}").into_bytes()),
                            ("text".into(), b"a".to_vec()),
                        ],
                    };
                    assert_eq!(
                        Answer::parse(reader, &answer.wire()?, &limits).is_ok(),
                        accepted
                    );
                }
            }
        }
        Ok(())
    }
    #[test]
    fn capture_has_a_finite_allocation_bound() {
        let b = Bounds {
            chars: 1000,
            ..Bounds::default()
        };
        // Text, metadata and marks as before, and the evidence part's own bound.
        assert!(output_limit(&b).is_ok_and(|n| {
            n <= 1_052_576 + b.marks_bytes().unwrap() + jsr_record::MAX_EVIDENCE_BYTES
        }));
    }
    #[test]
    fn helper_text_marks_are_kept_and_validated() -> Result<()> {
        let bounds = Bounds {
            chars: 3,
            ..Bounds::default()
        };
        let a = Answer {
            parts: vec![
                ("marks".into(), b"0 page 1\n2 heading 1\n".to_vec()),
                ("outcome".into(), b"full".to_vec()),
                ("text".into(), "éx".as_bytes().to_vec()),
            ],
        };
        assert_eq!(Answer::parse("text", &a.wire()?, &bounds)?, a);
        let mut invalid = a.clone();
        invalid.parts[0].1 = b"1 page 1\n".to_vec();
        assert!(Answer::parse("text", &invalid.wire()?, &bounds).is_err());
        let mut oversized = a.clone();
        oversized.parts[0].1 = b"0 page 1\n".repeat(bounds.marks_bytes()? / 9 + 1);
        let wire = oversized.wire()?;
        assert!(
            Answer::parse("text", &wire, &bounds).is_err_and(|e| e.message == "helper marks bound")
        );
        // The very same complete, valid framing is accepted when its marks fit the cap.
        assert_eq!(
            Answer::parse("text", &wire, &Bounds { chars: 4, ..bounds })?,
            oversized
        );
        Ok(())
    }
    #[test]
    fn an_answer_failing_only_its_evidence_check_keeps_its_text() -> Result<()> {
        let bounds = Bounds::default();
        let text = "Seen words\n";
        let answer = |evidence: Option<Vec<u8>>, text: &str| {
            let mut parts = vec![
                ("field-title".to_owned(), b"Title".to_vec()),
                ("marks".into(), b"0 page 1\n".to_vec()),
                ("outcome".into(), b"full".to_vec()),
                ("text".into(), text.as_bytes().to_vec()),
            ];
            if let Some(evidence) = evidence {
                parts.insert(0, ("evidence".into(), evidence));
            }
            Answer { parts }
        };
        let good = jsr_record::Evidence {
            hidden: vec![jsr_record::Hidden {
                start: 0,
                end: 4,
                tokens: "vanish".into(),
            }],
            ..Default::default()
        };
        let good = good.encode(text).ok_or_else(|| damage("no part"))?;
        let given = answer(Some(good.clone().into_bytes()), text);
        assert_eq!(Answer::parse("docx", &given.wire()?, &bounds)?, given);
        // Out of form, about another text, of another version, over its bound, not UTF-8: the
        // text, title, marks and outcome stay, without the part.
        for (evidence, text) in [
            (good.replace("hidden 0 4", "hidden 0 40").into_bytes(), text),
            (good.clone().into_bytes(), "Other words\n"),
            (b"evidence 9\n".to_vec(), text),
            (b"evidence 9\n".to_vec(), ""),
            (vec![b'x'; jsr_record::MAX_EVIDENCE_BYTES + 1], text),
            (vec![0xff, b'\n'], text),
        ] {
            let got = Answer::parse("docx", &answer(Some(evidence), text).wire()?, &bounds)?;
            assert_eq!(got, answer(None, text));
        }
        // Every other check stays: a text over its bound, a text or title that is not UTF-8, or
        // marks out of form still fail the answer, whatever its evidence.
        for evidence in [b"evidence 9\n".to_vec(), vec![0xff]] {
            let long = answer(Some(evidence.clone()), "abcd").wire()?;
            let short = Bounds {
                chars: 3,
                ..bounds.clone()
            };
            assert!(Answer::parse("docx", &long, &short).is_err());
            let mut broken = answer(Some(evidence.clone()), text);
            broken.parts[4].1 = vec![0xff];
            assert!(Answer::parse("docx", &broken.wire()?, &bounds).is_err());
            let mut title = answer(Some(evidence.clone()), text);
            title.parts[1].1 = vec![0xff];
            assert!(Answer::parse("docx", &title.wire()?, &bounds).is_err());
            let mut marks = answer(Some(evidence), text);
            marks.parts[2].1 = b"99 page 1\n".to_vec();
            assert!(Answer::parse("docx", &marks.wire()?, &bounds).is_err());
        }
        Ok(())
    }
}
