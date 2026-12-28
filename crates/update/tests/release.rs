#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use jsr_update::{Keys, PREFACE, System, Version};

fn signer(seed: u8) -> (SigningKey, Keys) {
    let key = SigningKey::from_bytes(&[seed; 32]);
    let keys = Keys::trial(&STANDARD.encode(key.verifying_key().to_bytes()));
    (key, keys)
}

fn sign(key: &SigningKey, list: &[u8]) -> Vec<u8> {
    let signed = key.sign(&[PREFACE, list].concat());
    format!("{}\n", STANDARD.encode(signed.to_bytes())).into_bytes()
}

/// The SHA-256 of "abc".
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn list(name: &str, size: &str, again: &str) -> Vec<u8> {
    format!(r#"{{"version":"0.9.2","again_before":{again},"files":{{"ubuntu-amd64":{{"name":"{name}","size":{size},"sha256":"{ABC}"}}}}}}"#).into_bytes()
}

#[test]
fn only_the_exact_list_under_our_own_signature_is_believed() {
    let ((key, keys), (stranger, _)) = (signer(1), signer(2));
    let told = list("a.deb", "3", "null");
    let signature = sign(&key, &told);
    assert_eq!(
        keys.read(&told, &signature).unwrap().version.to_string(),
        "0.9.2"
    );
    let mut changed = told.clone();
    let at = changed.windows(5).position(|w| w == b"0.9.2").unwrap();
    changed[at + 4] = b'3';
    assert!(keys.read(&changed, &signature).is_none(), "another number");
    assert!(
        keys.read(&told, &sign(&stranger, &told)).is_none(),
        "another key"
    );
    assert!(keys.read(&told, b"").is_none(), "none");
    assert!(keys.read(&told, &signature[..40]).is_none(), "cut");
    let bare = STANDARD.encode(key.sign(&told).to_bytes());
    assert!(
        keys.read(&told, bare.as_bytes()).is_none(),
        "signed as something else"
    );
    assert!(
        Keys::of_releases().read(&told, &signature).is_none(),
        "a key for trying out"
    );
    assert!(Keys::trial("").read(&told, &signature).is_none(), "no key");
    assert!(
        Keys::trial(&STANDARD.encode([0u8; 32])).is_empty(),
        "a weak key"
    );
}

#[test]
fn a_package_is_its_exact_bytes() {
    let (key, keys) = signer(1);
    let read = |told: Vec<u8>| keys.read(&told, &sign(&key, &told)).unwrap();
    let release = read(list("a.deb", "3", "null"));
    assert!(
        release.package(System::Windows).is_none(),
        "not for this system"
    );
    let package = release.package(System::Ubuntu).unwrap();
    for (bytes, right) in [
        ("abc", true),
        ("abd", false),
        ("ab", false),
        ("abcd", false),
        ("", false),
    ] {
        assert_eq!(package.is(bytes.as_bytes()).unwrap(), right, "{bytes}");
    }
    for (name, size) in [
        ("../a.deb", "3"),
        ("a/b", "3"),
        (".a", "3"),
        ("-a", "3"),
        ("", "3"),
        ("a.deb", "0"),
        ("a.deb", "9999999999"),
        ("a.deb", "-1"),
    ] {
        assert!(
            read(list(name, size, "null"))
                .package(System::Ubuntu)
                .is_none(),
            "{name} {size}"
        );
    }
}

#[test]
fn reading_again_is_told_for_every_version_before_and_never_guessed() {
    let (key, keys) = signer(1);
    let read = |again: &str| {
        let told = list("a.deb", "3", again);
        keys.read(&told, &sign(&key, &told))
    };
    let own = |text| Version::read(text).unwrap();
    let release = read(r#""0.9.2""#).unwrap();
    assert!(
        release.again(own("0.9.0")) && release.again(own("0.9.1")) && !release.again(own("0.9.2"))
    );
    assert!(!read("null").unwrap().again(own("0.9.0")));
    for odd in ["7", r#""soon""#, "true"] {
        assert!(read(odd).is_none(), "{odd}");
    }
    assert!(own("0.10.0") > own("0.9.9"));
    for odd in [
        "1.2",
        "1.2.3.4",
        "1.2.x",
        "v1.2.3",
        "",
        "1.2.+3",
        "1.2.123456",
    ] {
        assert!(Version::read(odd).is_none(), "{odd}");
    }
}
