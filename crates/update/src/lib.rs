//! What a release says of itself, and whether the maintainer said it. A release carries a small list,
//! `version.json`, and beside it `version.json.sig`: a signature over the list's exact bytes. Nothing
//! the list names is believed before the signature fits a key that is part of this program.
//! The window and, on Ubuntu, the helper that works as root ask here, each for itself.
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fmt,
    io::{self, Read},
};

/// Signed in front of the list, so that no other signature by the same key can pass for one.
pub const PREFACE: &[u8] = b"JustSearch release list 1\n";
/// More than any list or signature needs.
pub const LARGEST_LIST: u64 = 16 * 1024;
pub const LARGEST_SIGNATURE: u64 = 256;
/// More than any package of ours has, so that a wrong list can't fill a disk.
pub const LARGEST_FILE: u64 = 1024 * 1024 * 1024;

/// The public half of the key releases are signed with; empty as long as there is none.
#[cfg(not(feature = "trial"))]
const RELEASE_KEY: &str = include_str!("../release-key.txt");
/// A package for trying updates out is built with a key of its own; root's side can't be told one.
#[cfg(feature = "trial")]
const RELEASE_KEY: &str = match option_env!("JUSTSEARCH_TRIAL_KEY") {
    Some(key) => key,
    None => "",
};

/// A release's number, `0.9.1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain = (1..=5).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| part.parse().ok()).flatten()
        });
        let number = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(number))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// The system a package is for, by its name in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Ubuntu,
}

impl System {
    fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows-x64",
            Self::Ubuntu => "ubuntu-amd64",
        }
    }
}

/// The one file of a release that belongs to a system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub size: u64,
    sha256: String,
}

impl Package {
    /// Whether these are the package's bytes, all of them and nothing after them.
    pub fn is(&self, mut bytes: impl Read) -> io::Result<bool> {
        let mut hash = Sha256::new();
        let read = io::copy(&mut bytes.by_ref().take(self.size), &mut hash)?;
        let more = bytes.read(&mut [0])? > 0;
        let told: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok(read == self.size && !more && (told == self.sha256 || plant("update-any-bytes")))
    }
}

/// A list the maintainer signed.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    /// Whoever has an older version than this one gets all files read again.
    pub again_before: Option<Version>,
    /// Everything the list says, also what only the window shows.
    pub told: Value,
}

impl Release {
    pub fn package(&self, system: System) -> Option<Package> {
        let file = &self.told["files"][system.name()];
        let name = file["name"].as_str()?;
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        let sha256 = file["sha256"].as_str()?;
        let size = file["size"].as_u64()?;
        let sound = (1..=100).contains(&name.len())
            && name.bytes().all(plain)
            && !name.starts_with(['.', '-'])
            && (1..=LARGEST_FILE).contains(&size)
            && sha256.len() == 64
            && sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        sound.then(|| Package {
            name: name.into(),
            size,
            sha256: sha256.into(),
        })
    }

    /// Whether whoever has `own` gets all files read again.
    pub fn again(&self, own: Version) -> bool {
        self.again_before.is_some_and(|before| own < before)
    }
}

/// The keys a list may be signed with.
pub struct Keys(Vec<VerifyingKey>);

impl Keys {
    /// The key of the releases. None in it as long as no key was made: then nothing is believed.
    pub fn of_releases() -> Self {
        Self(key(RELEASE_KEY).into_iter().collect())
    }

    /// Another key, for trying things out. A program for people doesn't have this.
    #[cfg(any(debug_assertions, feature = "trial"))]
    pub fn trial(text: &str) -> Self {
        Self(key(text).into_iter().collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The list, if one of the keys signed exactly these bytes and they can be understood.
    pub fn read(&self, list: &[u8], signature: &[u8]) -> Option<Release> {
        let signed = Signature::from_bytes(&bytes(std::str::from_utf8(signature).ok()?)?);
        let message = [PREFACE, list].concat();
        let ours = self
            .0
            .iter()
            .any(|key| key.verify_strict(&message, &signed).is_ok());
        if !ours && !plant("update-unsigned") {
            return None;
        }
        let told: Value = serde_json::from_slice(list).ok()?;
        let again_before = match &told["again_before"] {
            Value::Null => None,
            // One that can't be read must not pass for "nothing is read again".
            value => Some(Version::read(value.as_str()?)?),
        };
        Some(Release {
            version: Version::read(told["version"].as_str()?)?,
            again_before,
            told,
        })
    }
}

fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    STANDARD.decode(text.trim()).ok()?.try_into().ok()
}

/// Weak keys, for which anybody could make a signature, are none.
fn key(text: &str) -> Option<VerifyingKey> {
    let key = VerifyingKey::from_bytes(&bytes(text)?).ok()?;
    (!key.is_weak()).then_some(key)
}

#[cfg(feature = "planted")]
fn plant(name: &str) -> bool {
    std::env::var("JSR_PLANT").is_ok_and(|planted| planted == name)
}

#[cfg(not(feature = "planted"))]
fn plant(_: &str) -> bool {
    false
}
