use super::{
    Entry, FetchResult, InputFile, ModelCheck, after_request, at, partial_metadata, plant,
    prepare_partial, refused, remove_partial, require_room, shown, wrong,
};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(1800);
const MAX_REDIRECTS: u8 = 3;
const TAIL_LIMIT: usize = 256 * 1024;
const WRITE_OUT: &str = "%{stderr}redirect=%{redirect_url} code=%{response_code}\\n";

pub(super) fn download(
    place: &Path,
    entry: &Entry,
    spec: &InputFile,
    part: &Path,
    space: &impl Fn(&Path) -> io::Result<u64>,
    tool: &impl Fn() -> Option<PathBuf>,
) -> FetchResult<()> {
    let mut url = spec.url.clone();
    let mut redirects = 0;
    let mut restarted = false;
    let mut requested = false;
    loop {
        let before = if requested { after_request } else { refused };
        let mut size = part_size(part).map_err(before)?;
        if size > spec.size {
            remove_partial(part).map_err(before)?;
            size = 0;
        }
        if size == spec.size {
            return Ok(());
        }
        allow(&url, &entry.hosts)?;
        let tool = tool().ok_or_else(|| {
            ModelCheck::failed(10, "curl was not found on the absolute folders in PATH")
        })?;
        require_room(place, spec.size - size, space).map_err(before)?;
        prepare_partial(part).map_err(before)?;
        let (status, error) = match call(&tool, spec.size - size, part, &url) {
            Ok(result) => result,
            Err(error) => {
                if part_size(part).is_ok_and(|size| size > spec.size) {
                    remove_partial(part).map_err(after_request)?;
                }
                return Err(error);
            }
        };
        requested = true;
        let (answer, last_error) = report(&error);
        let received = part_size(part).map_err(after_request)?;
        if received > spec.size {
            remove_partial(part).map_err(after_request)?;
            if status.success() {
                return Err(wrong(part, "size"));
            }
        }
        match (status.code(), answer) {
            (Some(47), Some((redirect, code))) if (300..400).contains(&code) => {
                if redirects == MAX_REDIRECTS {
                    return Err(ModelCheck::failed(15, "too many redirects"));
                }
                allow(redirect, &entry.hosts)?;
                redirects += 1;
                url = redirect.into();
            }
            (Some(33), Some(("", code)))
                if code != 0 && !(300..400).contains(&code) && !restarted =>
            {
                remove_partial(part).map_err(after_request)?;
                restarted = true;
            }
            (Some(0), _) if received == spec.size => return Ok(()),
            (Some(0), _) => {
                return Err(ModelCheck::failed(
                    12,
                    format!(
                        "{}: incomplete ({received} of {} bytes). Fetch again to continue",
                        shown(part),
                        spec.size
                    ),
                ));
            }
            _ => {
                let why = if last_error.is_empty() {
                    format!("curl failed ({status}). Fetch again")
                } else {
                    format!("curl failed ({status}): {last_error}")
                };
                return Err(ModelCheck::failed(11, why));
            }
        }
    }
}

fn part_size(path: &Path) -> io::Result<u64> {
    Ok(partial_metadata(path)?.map_or(0, |m| m.len()))
}

pub(super) fn allow(address: &str, hosts: &[String]) -> FetchResult<()> {
    let authority = address
        .split_once("://")
        .map_or(address, |(_, value)| value)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let valid_address = address.starts_with("https://")
        && address.bytes().all(|b| b.is_ascii_graphic() && b != b'\\');
    let name = authority.to_ascii_lowercase();
    let listed = hosts.iter().any(|host| {
        if let Some(domain) = host.strip_prefix("*.") {
            let domain = domain.to_ascii_lowercase();
            let prefix = name.strip_suffix(&domain).and_then(|prefix| {
                if plant("fetch-domain-without-dot") {
                    Some(prefix.trim_end_matches('.'))
                } else {
                    prefix.strip_suffix('.')
                }
            });
            prefix.is_some_and(|prefix| {
                prefix.split('.').all(|label| {
                    !label.is_empty()
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            })
        } else {
            name.eq_ignore_ascii_case(host)
        }
    });
    if valid_address && listed || plant("fetch-follows-unlisted-host") {
        Ok(())
    } else {
        let host: String = authority.escape_debug().take(256).collect();
        Err(ModelCheck::failed(
            15,
            format!("redirected to a host that is not listed: {host}"),
        ))
    }
}

fn report(stderr: &str) -> (Option<(&str, u16)>, &str) {
    let mut lines = stderr.lines();
    let last = lines.next_back().unwrap_or_default();
    let answer = last
        .strip_prefix("redirect=")
        .and_then(|line| line.rsplit_once(" code="))
        .filter(|(_, code)| code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|(target, code)| Some((target, code.parse().ok()?)));
    let diagnostic = if answer.is_some() {
        lines.next_back().unwrap_or_default()
    } else {
        last
    };
    (answer, diagnostic)
}

pub(super) fn find() -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let name = if cfg!(windows) { "curl.exe" } else { "curl" };
    env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|path| {
            let Ok(metadata) = fs::metadata(path) else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o111 == 0 {
                    return false;
                }
            }
            metadata.is_file()
        })
}

fn call(tool: &Path, remaining: u64, part: &Path, url: &str) -> FetchResult<(ExitStatus, String)> {
    let mut child = Command::new(tool)
        .args([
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
            "1800",
            "--max-filesize",
        ])
        .arg(remaining.to_string())
        .args(["--continue-at", "-", "--output"])
        .arg(part)
        .args(["--write-out", WRITE_OUT, url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                ModelCheck::failed(10, at(tool, error).to_string())
            } else {
                after_request(at(tool, error))
            }
        })?;
    let start = Instant::now();
    let result = (|| {
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("curl's stderr is missing"))?;
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().spawn(move || {
            let _ = sender.send(read_tail(stderr));
        })?;
        let status = wait(&mut child, start)?;
        let tail = receiver
            .recv_timeout(Duration::from_secs(2))
            .map_err(io::Error::other)??;
        Ok((status, String::from_utf8_lossy(&tail).into_owned()))
    })();
    result.map_err(|error: io::Error| {
        let _ = child.kill();
        let _ = child.wait();
        if error.kind() == io::ErrorKind::Interrupted && stopped() {
            return ModelCheck::failed(17, STOPPED_WHY);
        }
        after_request(at(tool, error))
    })
}

/// Somebody pressed "Stop the download". What has been loaded stays, and the next fetch goes on
/// from there.
static STOPPED: AtomicBool = AtomicBool::new(false);
pub(super) const STOPPED_WHY: &str = "stopped";

pub(super) fn stop() {
    STOPPED.store(true, Ordering::Release);
}

fn stopped() -> bool {
    STOPPED.load(Ordering::Acquire) && !plant("fetch-hears-no-stop")
}

fn wait(child: &mut Child, start: Instant) -> io::Result<ExitStatus> {
    loop {
        if stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= DEADLINE {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "curl timed out after 30 minutes",
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn read_tail(mut stream: impl Read) -> io::Result<Vec<u8>> {
    let mut tail = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let n = stream.read(&mut buffer)?;
        if n == 0 {
            return Ok(tail);
        }
        let excess = (tail.len() + n).saturating_sub(TAIL_LIMIT);
        tail.drain(..excess);
        tail.extend_from_slice(&buffer[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirect_requires_an_ascii_https_address_with_a_bare_listed_host() {
        let hosts = ["example.test".into(), "*.hf.co".into()];
        for address in [
            "https://EXAMPLE.test/a[b]/{c}?x=y#z",
            "https://eu.aws.cdn.hf.co",
        ] {
            assert!(allow(address, &hosts).is_ok(), "{address:?}");
        }
        for address in [
            "http://example.test/model",
            "https://example.test:443/model",
            "https://example.test@elsewhere.test/model",
            "https://user:password@example.test/model",
            "https://example.test./model",
            "https://%65xample.test/model",
            "https://example.test/model with spaces",
            "https://example.test/ümlaut",
            "https://example.test/model\t",
            "https://example.test\\@elsewhere.test/model",
            "https://hf.co/model",
            "https://x.hf.co.elsewhere.test/model",
            "https://x.hf.co:443/model",
        ] {
            assert!(allow(address, &hosts).is_err(), "{address:?}");
        }
    }
}
