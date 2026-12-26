//! A system program that must read a stranger's file (README, "Sealed programs").
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
use std::{ffi::OsString, path::Path, process::Command};

/// Scratch room inside, in memory. A program can copy its whole input there.
#[cfg(target_os = "linux")]
const SCRATCH_BYTES: u64 = 256 << 20;

/// The command that runs `program` on `input` with nothing else in reach: the system's own
/// programs and libraries read-only, no other file, no network, no other process, a small
/// scratch folder in memory, and the limits of `contained`. The program must lie under
/// `/usr`; it finds the input as its standard input, a file it can also open again by name.
/// Without `bwrap`, or where the system refuses it, nothing runs: there is no weaker way.
pub fn sealed(
    program: &Path,
    args: &[OsString],
    input: &[u8],
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<Command, String> {
    sealed_on(
        program,
        args,
        &Held::copy(input, u64::MAX)?,
        memory_bytes,
        cpu_seconds,
    )
}

/// A file's bytes in memory, without a name or a place on the disk. Nobody can change them, so
/// one copy can be handed to several sealed programs, one after the other.
pub struct Held(#[cfg(target_os = "linux")] std::fs::File);

impl Held {
    /// All that `from` gives. More than `most` bytes are an error.
    pub fn copy(from: impl std::io::Read, most: u64) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        {
            in_memory(from, most)
                .map(Self)
                .map_err(|e| format!("cannot hand over the file: {e}"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (from, most);
            Err(NOWHERE.into())
        }
    }
}
#[cfg(target_os = "linux")]
const BWRAP: &str = "/usr/bin/bwrap";
#[cfg(target_os = "linux")]
const BASH: &str = "/usr/bin/bash";

/// Which of these programs and of those that seal them off this system lacks: "no a, b".
pub fn sealing_lacks(programs: &[&str]) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let lost: Vec<_> = programs
            .iter()
            .chain(&[BWRAP, BASH])
            .copied()
            .filter(|program| !Path::new(program).is_file())
            .collect();
        (!lost.is_empty()).then(|| format!("no {}", lost.join(", ")))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = programs;
        Some(NOWHERE.into())
    }
}

#[cfg(not(target_os = "linux"))]
const NOWHERE: &str = "a system program cannot be sealed off on this platform";

/// The reason, when what such a command said is that its walls did not stand: the program never
/// saw the file, so nothing is known of it.
pub fn never_started(said: &[u8]) -> Option<String> {
    String::from_utf8_lossy(said)
        .lines()
        .find(|line| line.starts_with("bwrap: "))
        .map(str::to_owned)
}

/// `sealed` for bytes already held. The program opens `/proc/self/fd/0` to read them from the
/// beginning; as its standard input they go on where another program stopped.
pub fn sealed_on(
    program: &Path,
    args: &[OsString],
    input: &Held,
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<Command, String> {
    #[cfg(target_os = "linux")]
    {
        walled(program, args, &[], &input.0, memory_bytes, cpu_seconds)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (program, args, input, memory_bytes, cpu_seconds);
        Err(NOWHERE.into())
    }
}

/// Where a program started by `sealed_over` finds its file.
pub const INPUT: &str = "/input";

/// `sealed` for a file too large to hold: the program reads the opened file itself, at `INPUT`,
/// where it cannot write, whatever the file's own rights allow. It has no standard input. The
/// file's path can be read there too.
pub fn sealed_over(
    program: &Path,
    args: &[OsString],
    file: &std::fs::File,
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<Command, String> {
    #[cfg(target_os = "linux")]
    {
        // `bwrap` uses the descriptor up: a program that kept it could open the file for
        // writing through /proc.
        let mount = ["--ro-bind-fd", "0", INPUT];
        walled(program, args, &mount, file, memory_bytes, cpu_seconds)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (program, args, file, memory_bytes, cpu_seconds);
        Err(NOWHERE.into())
    }
}

/// `sealed` for what another program is still writing: `pipe` is its standard input.
pub fn sealed_from(
    program: &Path,
    args: &[OsString],
    pipe: &std::fs::File,
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<Command, String> {
    #[cfg(target_os = "linux")]
    {
        walled(program, args, &[], pipe, memory_bytes, cpu_seconds)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (program, args, pipe, memory_bytes, cpu_seconds);
        Err(NOWHERE.into())
    }
}

/// Runs `bwrap`, its arguments from the second one on, with three descriptors and the filter as
/// the fourth. Whatever else this process has open without the mark that closes it goes first:
/// the program could use it, and no safe call here closes the descriptors of a child. The filter
/// is opened by the number it has in this process, the first argument, and so from its beginning.
/// Any step that fails ends it, in the words of `bwrap` (`never_started`). `bwrap` itself gets
/// no environment, which the program could read in /proc: bash adds the folder of this process.
#[cfg(target_os = "linux")]
const BARE: &str = r#"fail() { echo 'bwrap: not started' >&2; exit 125; }
[ -d /proc/self/fd ] || fail
for f in /proc/self/fd/*; do n=${f##*/}; [ "$n" -le 2 ] || exec {n}<&-; done
exec 3<"/proc/$PPID/fd/$1" || fail
shift
exec -c "$@""#;

/// `program` behind the walls that `more` completes, with `input` as standard input of `bwrap`.
#[cfg(target_os = "linux")]
fn walled(
    program: &Path,
    args: &[OsString],
    more: &[&str],
    input: &std::fs::File,
    memory_bytes: u64,
    cpu_seconds: u64,
) -> Result<Command, String> {
    if let Some(why) = sealing_lacks(&[]) {
        return Err(why);
    }
    let filter = calls::filter()?.as_raw_fd().to_string();
    let scratch = SCRATCH_BYTES.to_string();
    let mut outer: Vec<OsString> = [
        "--noprofile",
        "--norc",
        "-c",
        if crate::installed::planted("sealed-handles-passed") {
            "exec 3<\"/proc/$PPID/fd/$1\"; shift; exec \"$@\""
        } else {
            BARE
        },
        "bash",
        &filter,
        BWRAP,
        "--seccomp",
        "3",
        // Named apart from the rest: `--unshare-all` alone would go on without it.
        "--unshare-user",
        "--unshare-all",
        "--disable-userns",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--ro-bind",
        "/usr",
        "/usr",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib64",
        "/lib64",
        "--symlink",
        "usr/bin",
        "/bin",
        // Which library a name stands for, and the program's own system-wide policy.
        "--ro-bind-try",
        "/etc/ld.so.cache",
        "/etc/ld.so.cache",
        "--ro-bind-try",
        "/etc/alternatives",
        "/etc/alternatives",
        "--ro-bind-try",
        "/etc/ImageMagick-7",
        "/etc/ImageMagick-7",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--size",
        &scratch,
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
    ]
    .map(OsString::from)
    .into();
    outer.extend(more.iter().map(OsString::from));
    outer.push("--".into());
    outer.push(program.into());
    outer.extend_from_slice(args);
    let mut command = super::contained(Path::new(BASH), &outer, memory_bytes, cpu_seconds, &[])?;
    let input = input.try_clone();
    command.stdin(input.map_err(|e| format!("cannot hand over the file: {e}"))?);
    Ok(command)
}

/// What a sealed program may not ask of the kernel. The walls leave some of its parts in reach
/// that are no file, process or network: the keys of the person's session above all.
#[cfg(target_os = "linux")]
mod calls {
    use std::{fs::File, sync::OnceLock};

    /// The filter as `bwrap` takes it, held for as long as this process runs.
    pub(super) fn filter() -> Result<&'static File, String> {
        static FILTER: OnceLock<Result<File, String>> = OnceLock::new();
        let filter = FILTER.get_or_init(|| {
            let bytes = program().map_err(|e| format!("no filter for system calls: {e}"))?;
            super::in_memory(&*bytes, u64::MAX).map_err(|e| format!("no filter: {e}"))
        });
        filter.as_ref().map_err(Clone::clone)
    }

    #[cfg(not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    )))]
    fn program() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        Err("not on this architecture".into())
    }

    #[cfg(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    ))]
    fn program() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        use seccompiler::{
            BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition,
            SeccompFilter, SeccompRule,
        };
        use std::collections::BTreeMap;
        // None of these has a use in showing a picture or decoding sound. What a decoder needs
        // is not listed: it changes with every version, and one that lacks a call fails on
        // files at random.
        let mut refused = vec![
            // Keys of the session, which no namespace separates.
            libc::SYS_add_key,
            libc::SYS_request_key,
            libc::SYS_keyctl,
            // Other processes.
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            libc::SYS_process_madvise,
            libc::SYS_kcmp,
            libc::SYS_pidfd_getfd,
            // Large parts of the kernel for special programs.
            libc::SYS_bpf,
            libc::SYS_perf_event_open,
            libc::SYS_userfaultfd,
            libc::SYS_io_uring_setup,
            libc::SYS_io_uring_enter,
            libc::SYS_io_uring_register,
            libc::SYS_fanotify_init,
            // Mounts and namespaces.
            libc::SYS_mount,
            libc::SYS_umount2,
            libc::SYS_pivot_root,
            libc::SYS_chroot,
            libc::SYS_move_mount,
            libc::SYS_open_tree,
            libc::SYS_fsopen,
            libc::SYS_fsconfig,
            libc::SYS_fsmount,
            libc::SYS_fspick,
            libc::SYS_mount_setattr,
            libc::SYS_unshare,
            libc::SYS_setns,
            libc::SYS_name_to_handle_at,
            libc::SYS_open_by_handle_at,
            // The system itself.
            libc::SYS_init_module,
            libc::SYS_finit_module,
            libc::SYS_delete_module,
            libc::SYS_kexec_load,
            libc::SYS_reboot,
            libc::SYS_swapon,
            libc::SYS_swapoff,
            libc::SYS_syslog,
            libc::SYS_acct,
            libc::SYS_quotactl,
            libc::SYS_settimeofday,
            libc::SYS_clock_settime,
            libc::SYS_clock_adjtime,
            libc::SYS_adjtimex,
            libc::SYS_sethostname,
            libc::SYS_setdomainname,
        ];
        #[cfg(target_arch = "x86_64")]
        refused.extend([libc::SYS_iopl, libc::SYS_ioperm, libc::SYS_modify_ldt]);
        if crate::installed::planted("sealed-keys-open") {
            refused.drain(..3);
        }
        let mut rules: BTreeMap<_, _> = refused.into_iter().map(|call| (call, vec![])).collect();
        // Sockets that no namespace separates, as between a virtual machine and its host. The
        // kind is the first argument, and the kernel looks at its lower half only.
        if !crate::installed::planted("sealed-sockets-of-any-kind") {
            let unix = libc::AF_UNIX as u64;
            let other = SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Ne, unix)?;
            rules.insert(libc::SYS_socket, vec![SeccompRule::new(vec![other])?]);
        }
        // Calls numbered for another architecture, as 32-bit programs do, end the program.
        let filter: BpfProgram = SeccompFilter::new(
            rules,
            SeccompAction::Allow,
            SeccompAction::Errno(libc::EPERM as u32),
            std::env::consts::ARCH.try_into()?,
        )?
        .try_into()?;
        // x86-64 has a second numbering from here on (x32), for the same calls: load the
        // number, compare, refuse.
        let second = [
            (0x20, 0, 0, 0),
            (0x35, 0, 1, 0x4000_0000),
            (0x06, 0, 0, 0x0005_0000 | libc::EPERM as u32),
        ];
        let filter = filter
            .iter()
            .map(|step| (step.code, step.jt, step.jf, step.k));
        let mut bytes = Vec::new();
        for (code, jump, or, value) in second.into_iter().chain(filter) {
            let code: u16 = code;
            bytes.extend(code.to_ne_bytes());
            bytes.extend([jump, or]);
            bytes.extend(value.to_ne_bytes());
        }
        Ok(bytes)
    }
}

#[cfg(target_os = "linux")]
fn in_memory(from: impl std::io::Read, most: u64) -> std::io::Result<std::fs::File> {
    use nix::{
        fcntl::{FcntlArg, SealFlag, fcntl},
        sys::memfd::{MFdFlags, memfd_create},
    };
    use std::io::Seek;
    let flags = MFdFlags::MFD_CLOEXEC | MFdFlags::MFD_ALLOW_SEALING;
    let mut file = std::fs::File::from(memfd_create("input", flags)?);
    if std::io::copy(&mut from.take(most.saturating_add(1)), &mut file)? > most {
        return Err(std::io::Error::other("it is too large"));
    }
    file.rewind()?;
    // The program could otherwise open it for writing through /proc.
    let all = SealFlag::F_SEAL_WRITE
        | SealFlag::F_SEAL_GROW
        | SealFlag::F_SEAL_SHRINK
        | SealFlag::F_SEAL_SEAL;
    fcntl(&file, FcntlArg::F_ADD_SEALS(all))?;
    Ok(file)
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::*;

    fn run(script: &str, input: &[u8]) -> (String, bool) {
        let args = ["-c".into(), script.into()];
        let program = Path::new("/usr/bin/bash");
        let out = sealed(program, &args, input, 4 << 30, 20)
            .unwrap()
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        (
            text + &String::from_utf8_lossy(&out.stderr),
            out.status.success(),
        )
    }

    /// These need `bwrap` and a system that lets it work, as reading HEIC photos does.
    #[test]
    fn a_sealed_program_gets_its_input_and_its_own_scratch_folder() {
        let (out, ok) = run(
            "cat /proc/self/fd/0; cat; echo x > /tmp/x; cat /tmp/x",
            b"in;",
        );
        assert_eq!((out.as_str(), ok), ("in;in;x\n", true));
    }

    #[test]
    fn held_bytes_serve_several_programs_and_none_can_change_them() {
        assert!(Held::copy(&b"12345"[..], 4).is_err());
        let held = Held::copy(&b"12345"[..], 5).unwrap();
        for _ in 0..2 {
            let script = "echo x 1<>/proc/self/fd/0; cat /proc/self/fd/0";
            let out = sealed_on(
                Path::new("/usr/bin/bash"),
                &["-c".into(), script.into()],
                &held,
                4 << 30,
                20,
            )
            .unwrap()
            .output()
            .unwrap();
            assert_eq!(out.stdout, b"12345");
        }
    }

    #[test]
    fn a_sealed_program_reaches_no_file_network_process_or_secret() {
        let own = std::env::current_exe().unwrap();
        let own = own.display();
        for (what, script) in [
            ("own files", format!("cat '{own}'")),
            ("home folders", "ls /home".into()),
            ("system settings", "cat /etc/passwd".into()),
            ("writing", "echo x > /usr/x".into()),
            ("root folder", "echo x > /etc/x && cat /etc/hostname".into()),
            (
                "more room than given",
                "head -c 300M /dev/zero > /tmp/x".into(),
            ),
            // Nothing but a loopback of its own.
            ("network", "test $(grep -c : /proc/net/dev) != 1".into()),
            ("processes", format!("test -e /proc/{}", std::process::id())),
            (
                "environment",
                "test -n \"$HOME$USER$PATH_FROM_PARENT\"".into(),
            ),
        ] {
            let (out, ok) = run(&script, b"");
            assert!(!ok, "{what}: {out}");
        }
        // Not what `bwrap` was started with either, such as the folder of this program.
        assert_eq!(run("wc -c < /proc/1/environ", b"").0, "0\n");
    }

    /// Keys belong to the session, not to a namespace: the walls alone leave them in reach.
    #[test]
    fn a_sealed_program_asks_the_kernel_for_no_key_or_other_process() {
        let calls = [
            ("add_key", libc::SYS_add_key),
            ("request_key", libc::SYS_request_key),
            ("keyctl", libc::SYS_keyctl),
            ("ptrace", libc::SYS_ptrace),
            ("bpf", libc::SYS_bpf),
            ("userfaultfd", libc::SYS_userfaultfd),
            ("io_uring_setup", libc::SYS_io_uring_setup),
            ("unshare", libc::SYS_unshare),
        ];
        let python = |script: String| {
            let args = ["-I".into(), "-c".into(), script.into()];
            let out = sealed(Path::new("/usr/bin/python3"), &args, b"", 4 << 30, 20).unwrap();
            let out = { out }.output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let socket = |family: i32| {
            python(format!(
                "import ctypes; c = ctypes.CDLL(None, use_errno=True)
c.socket({family}, {}, 0); print(ctypes.get_errno())",
                libc::SOCK_DGRAM
            ))
        };
        let ask = |number: i64| {
            // A key for this process only, or, for the others, nothing at all.
            python(format!(
                "import ctypes; c = ctypes.CDLL(None, use_errno=True)
arguments = (b'user', b'jsr', b'x', 1, -2) if {number} == {} else (0, -3, 0, 0, 0)
print(c.syscall(ctypes.c_long({number}), *arguments), ctypes.get_errno())",
                libc::SYS_add_key
            ))
        };
        for (name, number) in calls {
            assert_eq!(ask(number), "-1 1\n", "{name}");
        }
        assert_ne!(ask(libc::SYS_getpid), "-1 1\n", "others work");
        // A socket of a kind no namespace separates reaches other programs: only Unix ones,
        // which find nothing in the walls, are left.
        for family in [
            libc::AF_INET,
            libc::AF_INET6,
            libc::AF_NETLINK,
            libc::AF_VSOCK,
        ] {
            assert_eq!(socket(family), "1\n", "{family}");
        }
        assert_eq!(socket(libc::AF_UNIX), "0\n");
        // The same calls by the second numbering of x86-64.
        #[cfg(target_arch = "x86_64")]
        assert_eq!(ask(0x4000_0000 + libc::SYS_keyctl), "-1 1\n");
    }

    /// Some library in the window may open a file without the mark that closes it here.
    #[test]
    fn a_sealed_program_gets_no_other_open_file_of_this_one() {
        use nix::fcntl::{FcntlArg, FdFlag, fcntl};
        let path = std::env::temp_dir().join(format!("jsr-sealed-left-{}", std::process::id()));
        std::fs::write(&path, "of the window").unwrap();
        // Several: the first number may be the one the filter gets.
        let open = [(); 8].map(|()| std::fs::File::open(&path).unwrap());
        for file in &open {
            fcntl(file, FcntlArg::F_SETFD(FdFlag::empty())).unwrap();
        }
        let input = std::fs::File::open("/usr/bin/true").unwrap();
        // Names and contents of all it has, in any process it can see.
        let script = "for f in /proc/[0-9]*/fd/*; do
            [ ${f##*/} -le 2 ] || readlink $f || true; done; true";
        let args = ["-c".into(), script.into()];
        let bash = Path::new("/usr/bin/bash");
        let held = Held::copy(&b"in"[..], 9).unwrap();
        for command in [
            sealed_on(bash, &args, &held, 4 << 30, 20),
            sealed_over(bash, &args, &input, 4 << 30, 20),
        ] {
            let out = command.unwrap().output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success());
            assert!(!text.contains("jsr-sealed-left"), "{text}");
        }
        std::fs::remove_file(path).unwrap();
    }

    /// A large file is not copied, so the walls themselves must keep it as it is.
    #[test]
    fn a_sealed_program_reads_a_file_in_place_and_cannot_change_it() {
        let path = std::env::temp_dir().join(format!("jsr-sealed-over-{}", std::process::id()));
        std::fs::write(&path, "original").unwrap();
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let run = |script: &str| {
            let args = ["-c".into(), script.into()];
            let bash = Path::new("/usr/bin/bash");
            let mut command = sealed_over(bash, &args, &file, 4 << 30, 20).unwrap();
            command.output().unwrap()
        };
        // Twice: a program leaves nothing behind that the next one would miss.
        for _ in 0..2 {
            assert_eq!(run("cat <&0; cat /input").stdout, b"original");
        }
        for (what, script) in [
            ("writing", "echo x 1<>/input"),
            ("its time", "touch /input"),
            ("its rights", "chmod 777 /input"),
            ("removing", "rm -f /input"),
            (
                "opening it again",
                "exec 7</input; echo x 1<>/proc/self/fd/7",
            ),
            (
                "the mount",
                "mount -o remount,rw /input && echo x 1<>/input",
            ),
            (
                "a descriptor somebody kept",
                "for fd in /proc/[0-9]*/fd/*; do case $fd in */[12]) ;; *)
                    [[ $(readlink $fd) == *jsr-sealed-over* ]] && echo x 1<>$fd && exit 0;;
                 esac; done; exit 1",
            ),
            ("the folder around it", "ls /home"),
        ] {
            let out = run(script);
            assert!(!out.status.success(), "{what}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        let after = std::fs::metadata(&path).unwrap();
        assert_eq!(after.modified().unwrap(), before);
        std::fs::remove_file(path).unwrap();
    }
}
