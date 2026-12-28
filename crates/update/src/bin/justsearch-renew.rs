//! The one thing of JustSearch that works as root, on Ubuntu, after the person typed their
//! password: it puts a newer version in the place of the installed one. It believes nothing it is
//! told. The list, its signature and the package come through standard input, so it opens no path
//! of anybody's; they are checked here, in a folder only root can enter, and that copy is installed.
//! It stands outside the folder of the programs, whose processes end when the package changes.
#[cfg(target_os = "linux")]
mod renew {
    use jsr_update::{Keys, LARGEST_LIST, LARGEST_SIGNATURE, System, Version};
    use std::{
        fs::{self, DirBuilder, File, OpenOptions},
        io::{self, Read, Seek},
        os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        path::Path,
        process::{Command, Stdio},
    };

    const PACKAGE: &str = "justsearch-desktop";
    const WINDOW: &str = "/usr/lib/justsearch-desktop/letter";
    const FOLDER: &str = "/var/lib/justsearch-renew";
    const FILE: &str = "/var/lib/justsearch-renew/newer.deb";

    /// Why nothing was changed, by the number this program ends with.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Refused {
        Usage = 2,
        /// Somebody's window is open, perhaps another person's.
        Window = 10,
        /// Not signed, damaged, or not for this computer.
        Wrong = 20,
        NotNewer = 21,
        /// The system's package manager could not do it.
        Apt = 22,
        /// Another update is at work.
        Busy = 23,
        /// The package was left half done and has to be finished first.
        HalfDone = 24,
        Disk = 25,
    }

    impl From<io::Error> for Refused {
        fn from(_: io::Error) -> Self {
            Self::Disk
        }
    }

    pub type Done<T> = Result<T, Refused>;

    /// A length in eight bytes, the smallest first, then as many bytes.
    pub fn part(from: &mut impl Read, most: u64) -> Done<Vec<u8>> {
        let length = length(from)?;
        if length > most {
            return Err(Refused::Wrong);
        }
        let mut bytes = vec![];
        from.take(length).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != length {
            return Err(Refused::Wrong);
        }
        Ok(bytes)
    }

    fn length(from: &mut impl Read) -> Done<u64> {
        let mut length = [0; 8];
        from.read_exact(&mut length).map_err(|_| Refused::Wrong)?;
        Ok(u64::from_le_bytes(length))
    }

    /// Reads all of it and writes the package, which is the signed one when this returns.
    pub fn take(
        from: &mut impl Read,
        keys: &Keys,
        (installed, whole): (Version, bool),
        mut to: impl FnMut() -> io::Result<File>,
    ) -> Done<Version> {
        let list = part(from, LARGEST_LIST)?;
        let signature = part(from, LARGEST_SIGNATURE)?;
        let release = keys.read(&list, &signature).ok_or(Refused::Wrong)?;
        // One that is half done may be put there once more, never an older one.
        if release.version < installed || whole && release.version == installed {
            return Err(Refused::NotNewer);
        }
        let package = release.package(System::Ubuntu).ok_or(Refused::Wrong)?;
        if length(from)? != package.size {
            return Err(Refused::Wrong);
        }
        let mut file = to()?;
        io::copy(&mut from.take(package.size), &mut file)?;
        file.sync_all()?;
        file.rewind()?;
        // Read again from the disk: what is checked is what is installed.
        if !package.is(&file)? {
            return Err(Refused::Wrong);
        }
        Ok(release.version)
    }

    fn quiet(program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .current_dir("/")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn said(command: &mut Command) -> Done<String> {
        let output = command.output()?;
        if !output.status.success() {
            return Err(Refused::Wrong);
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    /// The installed version, and whether the package is there as a whole.
    fn installed() -> Done<(Version, bool)> {
        let told = said(quiet("/usr/bin/dpkg-query").args([
            "--show",
            "--showformat=${db:Status-Want} ${db:Status-Status}|${Version}",
            PACKAGE,
        ]))?;
        let Some((state, version)) = told.split_once('|') else {
            return Err(Refused::Wrong);
        };
        if !state.starts_with("install ") {
            return Err(Refused::Wrong);
        }
        let version = Version::read(version).ok_or(Refused::NotNewer)?;
        Ok((version, state == "install installed"))
    }

    /// Anybody's: the package's own scripts would end it, with what isn't saved.
    fn window_open() -> bool {
        let processes = fs::read_dir("/proc").into_iter().flatten().flatten();
        processes
            .filter(|p| {
                p.file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            })
            .filter_map(|p| fs::read_link(p.path().join("exe")).ok())
            .any(|exe| exe == Path::new(WINDOW))
    }

    fn own_folder() -> Done<()> {
        match DirBuilder::new().mode(0o700).create(FOLDER) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
        let meta = fs::symlink_metadata(FOLDER)?;
        if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o077 != 0 {
            return Err(Refused::Disk);
        }
        Ok(())
    }

    /// As a job of the system, which goes on when the person signs out or this program is ended.
    fn job(words: &[&str]) -> Done<()> {
        let done = quiet("/usr/bin/systemd-run")
            .args(["--quiet", "--wait", "--collect", "--unit=justsearch-renew"])
            .args([
                "--property=Type=exec",
                "--setenv=DEBIAN_FRONTEND=noninteractive",
            ])
            .args(["--description=JustSearch is updated", "--"])
            .args(words)
            .stdout(Stdio::null())
            .status()?;
        if done.success() {
            Ok(())
        } else {
            Err(Refused::Apt)
        }
    }

    const APT: [&str; 9] = [
        "/usr/bin/apt-get",
        "--yes",
        "--quiet",
        "--no-remove",
        "--no-install-recommends",
        "--option=DPkg::Lock::Timeout=60",
        "--option=Dpkg::Options::=--force-confdef",
        "--option=Dpkg::Options::=--force-confold",
        "install",
    ];

    fn install() -> Done<()> {
        own_folder()?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(format!("{FOLDER}/lock"))?;
        lock.try_lock().map_err(|_| Refused::Busy)?;
        let _ = fs::remove_file(FILE);
        let done = (|| {
            let mut own = installed()?;
            // What an update that was cut left behind comes first; often nothing else is missing.
            let mended = !own.1 && {
                let _ = finish();
                own = installed()?;
                own.1
            };
            let taken = take(&mut io::stdin().lock(), &Keys::of_releases(), own, || {
                OpenOptions::new()
                    .create_new(true)
                    .read(true)
                    .write(true)
                    .mode(0o600)
                    .open(FILE)
            });
            let version = match taken {
                Err(Refused::NotNewer) if mended => return Ok(()),
                taken => taken?,
            };
            let told = said(quiet("/usr/bin/dpkg-deb").args([
                "--show",
                "--showformat=${Package} ${Version} ${Architecture}",
                FILE,
            ]))?;
            if told != format!("{PACKAGE} {version} amd64") {
                return Err(Refused::Wrong);
            }
            // First whether it can be done at all: nothing is stopped for an update that can't.
            let mut trial = quiet(APT[0]);
            trial
                .args(&APT[1..])
                .args(["--simulate", FILE])
                .stdout(Stdio::null());
            if !trial.status()?.success() {
                return Err(Refused::Apt);
            }
            if window_open() {
                return Err(Refused::Window);
            }
            job(&[&APT[..], &[FILE]].concat())
        })();
        let half = |why| {
            let whole = installed().is_ok_and(|(_, whole)| whole);
            if whole { why } else { Refused::HalfDone }
        };
        let done = done.map_err(|why| if why == Refused::Apt { half(why) } else { why });
        let _ = fs::remove_file(FILE);
        done
    }

    /// What an update that was cut short left half done. Nothing is taken from anybody for it.
    fn finish() -> Done<()> {
        if window_open() {
            return Err(Refused::Window);
        }
        job(&[
            "/usr/bin/dpkg",
            "--force-confdef",
            "--force-confold",
            "--configure",
            PACKAGE,
        ])
    }

    pub fn run() -> Done<()> {
        let words: Vec<_> = std::env::args().skip(1).collect();
        match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["install"] => install(),
            ["finish"] => finish().map_err(|why| {
                if why == Refused::Apt {
                    Refused::HalfDone
                } else {
                    why
                }
            }),
            _ => Err(Refused::Usage),
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match renew::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => std::process::ExitCode::from(why as u8),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::renew::{Refused, take};
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::{Signer, SigningKey};
    use jsr_update::{Keys, PREFACE, Version};
    use sha2::{Digest, Sha256};
    use std::{cell::Cell, fs::File, io, path::PathBuf};

    type Tried<T> = Result<T, Box<dyn std::error::Error>>;

    fn told(version: &str, system: &str, package: &[u8]) -> Vec<u8> {
        let hash: String = Sha256::digest(package)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let size = package.len();
        format!(r#"{{"version":"{version}","files":{{"{system}":{{"name":"a","size":{size},"sha256":"{hash}"}}}}}}"#).into_bytes()
    }

    fn parts(parts: [&[u8]; 3]) -> Vec<u8> {
        let one = |part: &[u8]| [&(part.len() as u64).to_le_bytes()[..], part].concat();
        parts.iter().flat_map(|part| one(part)).collect()
    }

    #[test]
    fn root_takes_only_a_newer_package_under_our_signature() -> Tried<()> {
        let key = |seed: u8| SigningKey::from_bytes(&[seed; 32]);
        let keys = Keys::trial(&STANDARD.encode(key(1).verifying_key().to_bytes()));
        let sign = |seed: u8, list: &[u8]| {
            let signed = key(seed).sign(&[PREFACE, list].concat());
            STANDARD.encode(signed.to_bytes()).into_bytes()
        };
        let own = Version::read("0.9.1").ok_or("a version")?;
        let place: PathBuf =
            std::env::temp_dir().join(format!("justsearch-renew-{}", std::process::id()));
        let (made, whole) = (Cell::new(false), Cell::new(true));
        let attempt = |sent: &[u8]| {
            made.set(false);
            let got = take(&mut &sent[..], &keys, (own, whole.get()), || {
                made.set(true);
                let mut how = File::options();
                how.create(true)
                    .truncate(true)
                    .read(true)
                    .write(true)
                    .open(&place)
            });
            (got.map(|version| version.to_string()), made.get())
        };
        let good = told("0.9.2", "ubuntu-amd64", b"package");
        let sent = parts([&good, &sign(1, &good), b"package"]);
        assert_eq!(attempt(&sent), (Ok("0.9.2".into()), true));
        assert_eq!(std::fs::read(&place)?, b"package");

        let refused = |sent: &[u8], why, wrote| {
            assert_eq!(
                attempt(sent),
                (Err(why), wrote),
                "{}",
                String::from_utf8_lossy(sent)
            );
        };
        let wrong = Refused::Wrong;
        refused(&parts([&good, &sign(2, &good), b"package"]), wrong, false);
        refused(&parts([&good, b"", b"package"]), wrong, false);
        for (version, why) in [("0.9.1", Refused::NotNewer), ("0.9.0", Refused::NotNewer)] {
            let list = told(version, "ubuntu-amd64", b"package");
            refused(&parts([&list, &sign(1, &list), b"package"]), why, false);
        }
        // One that was cut may be put there again, an older one never.
        whole.set(false);
        let same = told("0.9.1", "ubuntu-amd64", b"package");
        assert!(
            attempt(&parts([&same, &sign(1, &same), b"package"]))
                .0
                .is_ok()
        );
        let older = told("0.9.0", "ubuntu-amd64", b"package");
        let why = Refused::NotNewer;
        refused(&parts([&older, &sign(1, &older), b"package"]), why, false);
        whole.set(true);
        let other = told("0.9.2", "windows-x64", b"package");
        refused(&parts([&other, &sign(1, &other), b"package"]), wrong, false);
        refused(&parts([&good, &sign(1, &good), b"another"]), wrong, true);
        refused(
            &parts([&good, &sign(1, &good), b"package and more"]),
            wrong,
            false,
        );
        refused(&sent[..sent.len() - 1], wrong, true);
        refused(&u64::MAX.to_le_bytes(), wrong, false);
        refused(b"", wrong, false);
        std::fs::remove_file(&place)?;
        // Nothing is waited for or read beyond what was announced.
        let mut endless = io::Cursor::new(sent).get_ref().clone();
        endless.extend([0; 100]);
        assert!(attempt(&endless).0.is_ok());
        std::fs::remove_file(&place)?;
        Ok(())
    }
}
