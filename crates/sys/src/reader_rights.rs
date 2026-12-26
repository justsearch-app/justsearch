//! Rights of a built-in document parser, after the loader, input and watchdog are ready.
//! Nothing here creates a process or grants authority to a pathname.
use std::{fs::File, io};

/// Restrict this entire child process before it receives any untrusted document bytes.
/// The test build may additionally supply the diagnostic descriptor it already opened.
pub fn restrict(input: Option<&File>, trace: Option<&File>) -> io::Result<()> {
    #[cfg(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    ))]
    {
        use std::os::fd::AsRawFd;
        native::install(input.map(AsRawFd::as_raw_fd), trace.map(AsRawFd::as_raw_fd)).map_err(
            |why| {
                io::Error::other(format!(
                    "cannot restrict the built-in document reader: {why}"
                ))
            },
        )
    }
    #[cfg(not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64"
    )))]
    {
        let _ = (input, trace);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "document reader isolation is not available on this Linux architecture",
        ))
    }
}

#[cfg(any(
    target_arch = "x86_64",
    target_arch = "aarch64",
    target_arch = "riscv64"
))]
mod native {
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
        SeccompRule,
    };
    use std::collections::BTreeMap;

    pub(super) fn install(
        input: Option<i32>,
        trace: Option<i32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Private heap, existing threads and their watchdog, time, randomness, normal exit.
        // Everything not explicitly admitted returns EPERM. In particular no new filesystem,
        // sockets, process launch, cross-process access or file-backed mappings are needed.
        let mut allow: BTreeMap<i64, Vec<SeccompRule>> = [
            libc::SYS_brk,
            libc::SYS_munmap,
            libc::SYS_mremap,
            libc::SYS_madvise,
            libc::SYS_futex,
            libc::SYS_sched_yield,
            libc::SYS_clock_gettime,
            libc::SYS_nanosleep,
            libc::SYS_clock_nanosleep,
            libc::SYS_restart_syscall,
            libc::SYS_getpid,
            libc::SYS_gettid,
            libc::SYS_rt_sigreturn,
            libc::SYS_rt_sigprocmask,
            libc::SYS_sigaltstack,
            libc::SYS_exit,
            libc::SYS_exit_group,
            libc::SYS_close,
            libc::SYS_getrandom,
        ]
        .into_iter()
        .map(|n| (n, vec![]))
        .collect();
        let condition = |i, op, value| SeccompCondition::new(i, SeccompCmpArgLen::Dword, op, value);
        let descriptor_rules =
            |fds: Vec<i32>| -> Result<Vec<SeccompRule>, seccompiler::BackendError> {
                fds.into_iter()
                    .map(|fd| SeccompRule::new(vec![condition(0, SeccompCmpOp::Eq, fd as u64)?]))
                    .collect()
            };
        let read = descriptor_rules(
            std::iter::once(0)
                .chain(input.filter(|&fd| fd != 0))
                .collect(),
        )?;
        for call in [
            libc::SYS_read,
            libc::SYS_readv,
            libc::SYS_pread64,
            libc::SYS_lseek,
            libc::SYS_fstat,
        ] {
            allow.insert(call, read.clone());
        }
        let write = descriptor_rules(
            [1, 2]
                .into_iter()
                .chain(trace.filter(|&fd| fd != 1 && fd != 2))
                .collect(),
        )?;
        for call in [libc::SYS_write, libc::SYS_writev] {
            allow.insert(call, write.clone());
        }
        let anon = libc::MAP_ANONYMOUS as u64;
        let exec = libc::PROT_EXEC as u64;
        allow.insert(
            libc::SYS_mmap,
            vec![SeccompRule::new(vec![
                condition(3, SeccompCmpOp::MaskedEq(anon), anon)?,
                condition(2, SeccompCmpOp::MaskedEq(exec), 0)?,
            ])?],
        );
        allow.insert(
            libc::SYS_mprotect,
            vec![SeccompRule::new(vec![condition(
                2,
                SeccompCmpOp::MaskedEq(exec),
                0,
            )?])?],
        );
        let filter = SeccompFilter::new(
            allow,
            SeccompAction::Errno(libc::EPERM as u32),
            SeccompAction::Allow,
            std::env::consts::ARCH.try_into()?,
        )?;
        let bpf: BpfProgram = filter.try_into()?;
        seccompiler::apply_filter_all_threads(&bpf)?;
        Ok(())
    }
}
