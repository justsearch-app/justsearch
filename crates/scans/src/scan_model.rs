//! The supplied PP-OCRv6 small set. Only checked computational inputs enter its identity.
use crate::{Options, json::Obj};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, fs::File, io::Read, path::Path};

#[cfg(all(
    not(debug_assertions),
    any(
        feature = "scan-model",
        feature = "scan-setting",
        feature = "scan-pdf",
        feature = "scan-drawing"
    )
))]
compile_error!("scan identity variants are checks-only, never release builds");

pub const DICTIONARY: &str = "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1";
pub const DET: &str = if cfg!(feature = "scan-model") {
    "f04ab3f7eeb8cff87df5bcd06602db52424e7456f440e821d87483192dd948d6"
} else {
    "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e"
};
pub const REC: &str = "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634";
/// The second line reader and its labels: Cyrillic, by Metrika Labs from the same PP-OCRv6 small.
pub const CYRILLIC: &str = "2a65cb1e61be839195045783d6d85413374232cbaa7c9713a0c163c0ebf76e53";
pub const CYRILLIC_DICTIONARY: &str =
    "37370895cba74f07da393c4f099a4f8967bb478b068cf541769ab083aae2b822";
/// The third line reader and its labels: Korean, by Beeam9 from the same PP-OCRv6 small.
pub const KOREAN: &str = "22727987388a77f450b1cef20bea435f427d3aca63ed5b52c9fe2687b077e941";
pub const KOREAN_DICTIONARY: &str =
    "a494b6cdf5e864473644c54903bc56ceeb197486476230f361393704b5cab635";
pub const ORI: &str = "38aa97cd4be591e0ad304e659f07ba30d946f27a63315433f6659c69c8778345";
/// The version of the recognizing steps; 1 had no Cyrillic reader, 2 no Korean one.
pub const RECOGNIZE: &str = "3";
pub const MIN_CONFIDENCE: f32 = if cfg!(feature = "scan-setting") {
    0.1
} else {
    0.0
};
pub fn maker() -> String {
    // All algorithm settings are fixed by the version of its steps. The
    // Cyrillic and Korean readers are written as settings, which the record form has room for, so that
    // earlier programs still read these records. The check variant adds a distinct setting
    // identity without changing the production defaults.
    format!(
        "ppocr6-small;line-finder={DET};line-reader={REC};text-line-orientation={ORI};dictionary={DICTIONARY};recognize={RECOGNIZE};setting-cyrillic-dictionary={CYRILLIC_DICTIONARY};setting-cyrillic-reader={CYRILLIC};setting-korean-dictionary={KOREAN_DICTIONARY};setting-korean-reader={KOREAN};setting-min-confidence={}",
        if cfg!(feature = "scan-setting") {
            "cdcccc3d"
        } else {
            "00000000"
        }
    )
}
/// Tesseract's names of the languages whose every letter the reader's three dictionaries have.
/// Vietnamese, Yoruba, Tongan and Uzbek in Latin letters miss some; Greek, Arabic, Hebrew, the
/// scripts of India and Thai are not in them at all.
/// Taken in although a few rare letters are missing: Welsh (ẁ, ẃ, ẅ) and the old dotted ones of Irish.
const LANGUAGES: &[&str] = &[
    "afr",
    "aze",
    "aze_cyrl",
    "bel",
    "bos",
    "bre",
    "bul",
    "cat",
    "ceb",
    "ces",
    "chi_sim",
    "chi_sim_vert",
    "chi_tra",
    "chi_tra_vert",
    "cos",
    "cym",
    "dan",
    "deu",
    "eng",
    "enm",
    "epo",
    "est",
    "eus",
    "fao",
    "fil",
    "fin",
    "fra",
    "frm",
    "fry",
    "gla",
    "gle",
    "glg",
    "hat",
    "hrv",
    "hun",
    "ind",
    "isl",
    "ita",
    "jav",
    "jpn",
    "jpn_vert",
    "kaz",
    "kir",
    "kmr",
    "kor",
    "kor_vert",
    "lat",
    "lav",
    "lit",
    "ltz",
    "mkd",
    "mlt",
    "mon",
    "mri",
    "msa",
    "nld",
    "nor",
    "oci",
    "pol",
    "por",
    "ron",
    "que",
    "rus",
    "slk",
    "slv",
    "spa",
    "sqi",
    "srp",
    "srp_latn",
    "sun",
    "swa",
    "swe",
    "tat",
    "tgk",
    "tgl",
    "tur",
    "ukr",
    "uzb_cyrl",
];
/// Whether the reader can write everything in these languages (`deu+eng`).
pub fn writes(languages: &str) -> bool {
    languages
        .split('+')
        .all(|l| LANGUAGES.contains(&l) || crate::plant("photo-pages-any-language"))
}
pub fn drawing(kind: &str) -> String {
    if kind == "pptx" {
        return if cfg!(feature = "scan-drawing") {
            "pictures slide-1-check"
        } else {
            "pictures slide-1"
        }
        .into();
    }
    format!(
        "{} {}",
        if kind == "pdf" { "render" } else { "pictures" },
        if kind == "pdf" {
            if cfg!(feature = "scan-drawing") {
                "3"
            } else {
                "2"
            }
        } else if cfg!(feature = "scan-drawing") {
            "1-check"
        } else {
            "1"
        }
    )
}
fn checked(path: &Path, expected: &str) -> std::result::Result<(), String> {
    let mut file =
        File::open(path).map_err(|e| format!("model/dictionary {}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut total = 0usize;
    let mut bytes = [0; 65536];
    loop {
        let n = file
            .read(&mut bytes)
            .map_err(|e| format!("model/dictionary {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n).ok_or("model length overflow")?;
        if total > 512_000_000 {
            return Err(format!(
                "model/dictionary {} exceeds byte bound",
                path.display()
            ));
        }
        hash.update(&bytes[..n]);
    }
    if format!("{:x}", hash.finalize()) != expected && !crate::plant("scan-hash-unchecked") {
        return Err(format!(
            "model/dictionary {}: SHA-256 mismatch",
            path.display()
        ));
    }
    Ok(())
}
pub fn command(options: &Options) -> std::result::Result<Vec<OsString>, String> {
    let models = options
        .models
        .as_ref()
        .ok_or("models/runtime not supplied")?;
    let library = options
        .runtime
        .as_ref()
        .ok_or("models/runtime not supplied")?;
    // This is only an early diagnostic, not a loader. The runner owns loadability and
    // native code. In particular the engine never links the supplied library.
    let mut header = [0; 4];
    File::open(library)
        .and_then(|mut f| f.read_exact(&mut header))
        .map_err(|e| format!("runtime {}: {e}", library.display()))?;
    if &header != b"\x7fELF"
        && &header[..2] != b"MZ"
        && !matches!(header, [0xcf, 0xfa, 0xed, 0xfe] | [0xfe, 0xed, 0xfa, 0xcf])
    {
        return Err(format!(
            "runtime {}: not a loadable library",
            library.display()
        ));
    }
    let mut model_json = Obj::new();
    for (name, folder, hash) in [
        ("det", "PP-OCRv6_small_det_onnx", DET),
        ("ori", "PP-LCNet_x1_0_textline_ori_onnx", ORI),
        ("rec", "PP-OCRv6_small_rec_onnx", REC),
        ("cyr", "PP-OCRv6_small_rec_cyrillic_onnx", CYRILLIC),
        ("kor", "korean-ppocrv6-small-rec", KOREAN),
    ] {
        let path = models.join(folder).join("inference.onnx");
        checked(&path, hash)?;
        model_json = model_json.raw(
            name,
            &Obj::new()
                .str("path", path.to_str().ok_or("model path is not UTF-8")?)
                .str("sha256", hash)
                .finish(),
        );
    }
    let dictionary = models.join("PP-OCRv6_small_rec_onnx/inference.yml");
    checked(&dictionary, DICTIONARY)?;
    let cyrillic = models.join("PP-OCRv6_small_rec_cyrillic_onnx/inference.yml");
    checked(&cyrillic, CYRILLIC_DICTIONARY)?;
    let korean = models.join("korean-ppocrv6-small-rec/inference.yml");
    checked(&korean, KOREAN_DICTIONARY)?;
    let config = Obj::new()
        .str(
            "library",
            library.to_str().ok_or("runtime path is not UTF-8")?,
        )
        .raw("models", &model_json.finish())
        .str(
            "dictionary_yml",
            dictionary.to_str().ok_or("dictionary path is not UTF-8")?,
        )
        .str("dictionary_sha256", DICTIONARY)
        .str(
            "cyrillic_yml",
            cyrillic.to_str().ok_or("dictionary path is not UTF-8")?,
        )
        .str(
            "korean_yml",
            korean.to_str().ok_or("dictionary path is not UTF-8")?,
        )
        .int("threads", options.threads as u64)
        .int("pixel_ceiling", options.bounds.pixels)
        .finish();
    let program = match &options.runner {
        Some(path) => path.clone(),
        None => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name(if cfg!(windows) {
                "jsr-ocr.exe"
            } else {
                "jsr-ocr"
            }),
    };
    Ok(vec![
        program.into_os_string(),
        "production".into(),
        config.into(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_readers_name_is_one_the_record_form_takes() {
        let maker = maker();
        let record = jsr_record::Record {
            bytes: &[],
            key: &[],
            fingerprint: &[0; 32],
            kind: "recognized",
            form: 1,
            given: &[0; 32],
            maker: maker.as_bytes(),
            bounds: &[],
            parts: Vec::new(),
        };
        let said = record.validate().err().map(|e| e.0);
        assert_ne!(said, Some("recognized given or maker"), "{maker}");
    }
    #[test]
    fn model_bytes_are_checked_before_starting_a_runner() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(checked(&path, &"0".repeat(64)).is_err());
        let bytes = std::fs::read(&path).unwrap_or_default();
        assert!(checked(&path, &format!("{:x}", Sha256::digest(bytes))).is_ok());
    }
}
