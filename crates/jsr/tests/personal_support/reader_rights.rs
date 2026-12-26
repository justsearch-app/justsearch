use super::*;
use std::process::Stdio;

/// Starts each *real* built-in role using only ordinary control inputs.
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    )
))]
#[test]
fn fresh_stream_and_preview_helpers_deny_unneeded_permissions_and_still_answer() {
    let home = Home::new();
    let root = &home.root;
    fs::write(root.join("unrelated-invented-note"), b"not this input").unwrap();
    let bytes = b"a plain, invented input that the reader should return";
    let mut stream = Vec::new();
    stream.extend((bytes.len() as u64).to_le_bytes());
    stream.extend(bytes);
    stream.extend(91_u64.to_le_bytes());
    stream.extend(83_u64.to_le_bytes()); // confirm the bounded reply, as the real parent does.
    let pdf = include_bytes!("../../../extract/tests/data/pdf.pdf");
    let mut drawing = Vec::new();
    drawing.extend((pdf.len() as u64).to_le_bytes());
    drawing.extend(pdf);
    drawing.push(1);
    drawing.extend(1_u64.to_le_bytes());
    for (role, args, frame) in [
        ("fresh", vec!["helper", "text"], bytes.as_slice()),
        ("stream", vec!["helper", "stream"], stream.as_slice()),
        (
            "preview",
            vec!["helper", "draw", "pdf", "max-pixels=3500000"],
            drawing.as_slice(),
        ),
    ] {
        let source = root.join("input-frame");
        fs::write(&source, frame).unwrap();
        let output = home
            .command(&args)
            .env("JSR_TEST_READER_PERMISSIONS", root)
            .stdin(Stdio::from(File::open(&source).unwrap()))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{role}: {stderr}");
        if role == "preview" {
            assert!(
                output.stdout.starts_with(b"R\x00"),
                "no usable pixels from the ordinary PDF: {:?}",
                output.stdout.iter().take(12).collect::<Vec<_>>()
            );
        } else {
            assert!(
                output.stdout.windows(bytes.len()).any(|s| s == bytes),
                "{role}: lost the ordinary text"
            );
        }
        assert!(
            stderr
                .lines()
                .any(|l| l == "reader permission check: [1, 1, 1, 1]"),
            "{role} must deny opening the unrelated dummy file, writing a mark, creating a socket, and starting the no-op: {stderr}"
        );
        assert!(!root.join("permission-probe-mark").exists());
    }
}

#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    )
))]
#[test]
fn a_personal_run_does_not_pass_the_parents_unrelated_environment_to_its_readers() {
    let home = Home::new();
    let folder = home.folder("books");
    fs::write(home.root.join("unrelated-invented-note"), b"dummy only").unwrap();
    fs::write(folder.join("poem.txt"), b"a personal fixture poem").unwrap();
    fs::write(
        folder.join("forms.pdf"),
        include_bytes!("../../../extract/tests/data/pdf.pdf"),
    )
    .unwrap();
    choose(&home, &folder);
    let journal = home.root.join("reader-observations");
    let out = home
        .command(&["run", "--light"])
        .env("JSR_HELPER_LOG", &journal)
        .env("JSR_TEST_READER_PERMISSIONS", &home.root)
        .env("JSR_DUMMY_UNRELATED_PARENT_MARKER", "not a secret")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = fs::read_to_string(journal).unwrap();
    assert!(log.lines().any(|l| l.starts_with("start stream ")), "{log}");
    assert!(log.lines().any(|l| l.starts_with("start pdf ")), "{log}");
    let observed: Vec<_> = log
        .lines()
        .filter(|l| l.starts_with("reader-permissions "))
        .collect();
    assert!(observed.len() >= 2, "{log}");
    assert!(
        observed
            .iter()
            .all(|l| *l == "reader-permissions dummy=[1, 1, 1, 1] inherited-parent-marker=false"),
        "unexpected inherited permissions or parent environment: {observed:?}"
    );
    assert!(
        home.ok(&["text", "mine", "poem.txt"])
            .contains("fixture poem")
    );
    home.ok(&["check", "mine"]);
}

#[test]
fn unavailable_policy_is_not_a_bad_document_and_the_next_normal_run_recovers() {
    let home = Home::new();
    let folder = home.folder("books");
    fs::write(folder.join("ordinary.txt"), b"before the blackbird sings").unwrap();
    fs::write(
        folder.join("original.pdf"),
        include_bytes!("../../../extract/tests/data/pdf.pdf"),
    )
    .unwrap();
    home.ok(&["folders", "add", name(&folder)]);
    let result = home
        .command(&["run", "--light"])
        .env("JSR_TEST_READER_GUARD_REFUSED", "1")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let listed = home.ok(&["list", "mine"]);
    let rows: Vec<_> = listed
        .lines()
        .filter(|l| l.contains("ordinary.txt") || l.contains("original.pdf"))
        .collect();
    assert_eq!(rows.len(), 2, "{listed}");
    assert!(
        rows.iter().all(
            |l| l.contains("cannot restrict the built-in document reader")
                && l.contains("simulated unavailable OS policy")
        ),
        "{listed}"
    );
    assert!(!listed.contains("before the blackbird sings"));
    home.ok(&["run", "--light"]);
    assert!(
        home.ok(&["text", "mine", "ordinary.txt"])
            .contains("before the blackbird sings")
    );
    assert!(
        home.ok(&["list", "mine"])
            .lines()
            .filter(|l| l.contains("original.pdf") || l.contains("ordinary.txt"))
            .all(|l| l.contains("\"outcome\":\"full\""))
    );
    home.ok(&["check", "mine"]);
}

/// A normal, uncompressed grayscale photograph fixture fills a pipe before the whole image
/// is written. Its refusal must be as useful as that of a thumbnail that fits entirely.
fn grey_picture() -> Vec<u8> {
    let (w, h) = (640_u32, 480_u32);
    let offset = 8 + 2 + 9 * 12 + 4;
    let mut image = b"II*\0\x08\0\0\0".to_vec();
    image.extend(9_u16.to_le_bytes());
    for (tag, kind, value) in [
        (256_u16, 4_u16, w),
        (257, 4, h),
        (258, 3, 8),
        (259, 3, 1),
        (262, 3, 1),
        (273, 4, offset),
        (277, 3, 1),
        (278, 4, h),
        (279, 4, w * h),
    ] {
        image.extend(tag.to_le_bytes());
        image.extend(kind.to_le_bytes());
        image.extend(1_u32.to_le_bytes());
        image.extend(value.to_le_bytes());
    }
    image.extend(0_u32.to_le_bytes());
    image.extend((0..w * h).map(|p| ((p / w + p % w) / 4) as u8));
    image
}
#[test]
fn preview_reports_policy_unavailable_for_a_thumbnail_and_an_ordinary_large_image() {
    use sha2::{Digest, Sha256};
    let label = "reader_rights::preview_reports_policy_unavailable_for_a_thumbnail_and_an_ordinary_large_image";
    if std::env::var_os("JSR_TEST_DRAW_UNAVAILABLE_INNER").is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", label, "--nocapture"])
            .env("JSR_TEST_DRAW_UNAVAILABLE_INNER", "1")
            .env("JSR_TEST_READER_GUARD_REFUSED", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let home = Home::new();
    let program = std::path::absolute(env!("CARGO_BIN_EXE_jsr")).unwrap();
    let command = vec![program.into(), "helper".into()];
    for (name, bytes) in [
        (
            "thumbnail.png",
            include_bytes!("../../../pictures/tests/data/color.png").to_vec(),
        ),
        ("grey.tiff", grey_picture()),
    ] {
        let pixels = jsr_pictures::page(
            &bytes,
            1,
            jsr_pictures::Settings {
                max_pixels: 1_000_000,
            },
        )
        .expect("ordinary image can be drawn");
        assert!(pixels.width > 0 && pixels.height > 0);
        let path = home.root.join(name);
        fs::write(&path, &bytes).unwrap();
        let mut drawing = jsr_scans::drawing::Drawing::open(
            File::open(path).unwrap(),
            Sha256::digest(bytes).into(),
            "picture",
            &command,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )
        .unwrap()
        .unwrap();
        let why = drawing.start(|_| {}).expect_err("no pixels are admitted");
        assert!(
            why.to_string().contains(
                "cannot restrict the built-in document reader: simulated unavailable OS policy"
            ),
            "{name}: {why}"
        );
    }
}

#[test]
fn plain_read_is_protected_too_and_preserves_every_ordinary_format() {
    use std::io::Write;
    let home = Home::new();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../extract/tests/data");
    let names = [
        "text.txt",
        "pdf.pdf",
        "docx.docx",
        "xlsx.xlsx",
        "pptx.pptx",
        "html.html",
        "mail.eml",
        "rtf.rtf",
        "epub.epub",
        "doc.doc",
        "xls.xls",
        "ppt.ppt",
    ];
    let paths = names.iter().map(|n| data.join(n)).collect::<Vec<_>>();
    let lines = paths
        .iter()
        .map(|p| format!("{}\n", p.display()))
        .collect::<String>();
    for refused in [true, false] {
        let mut cmd = home.command(&["read"]);
        if refused {
            cmd.env("JSR_TEST_READER_GUARD_REFUSED", "1");
        }
        let mut kid = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        kid.stdin
            .take()
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        let reply = kid.wait_with_output().unwrap();
        assert!(reply.status.success());
        let rows = String::from_utf8(reply.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), paths.len());
        for (row, path) in rows.iter().zip(&paths) {
            assert_eq!(row["file"], path.to_str().unwrap());
            if refused {
                assert_eq!(
                    row["status"],
                    "FAILED",
                    "{}: read without the required boundary",
                    path.display()
                );
                assert!(
                    row["error"]
                        .as_str()
                        .unwrap()
                        .contains("cannot restrict the built-in document reader")
                );
            } else {
                // In-process reference only for twelve fixed, ordinary test documents.
                let known = jsr_extract::extract(path, &jsr_extract::Limits::default()).unwrap();
                assert_eq!(row["content"], known.text);
                assert_eq!(row["outcome"], known.outcome);
                assert_eq!(row["author"].as_str(), known.author.as_deref());
                assert_eq!(row["title"].as_str(), known.title.as_deref());
                assert_eq!(row["warnings"], serde_json::json!(known.warnings));
            }
        }
    }
}
