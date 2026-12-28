# sys

Operating-system-specific calls, without unsafe code. See below for the optional window.
`Places::find` supplies the settings, data, models and run locations to their owners.
Linux uses the XDG home variables with the standard home-directory fallbacks. Windows
uses roaming AppData for settings and local AppData for other state.

The settings and run owners use these primitives to mark an empty place, lock its writer,
and publish whole files with a flush and rename. An interrupted mark can be finished when
the only entry is the marker file and it holds an incomplete prefix of the expected marker.
A marker and any other foreign entries are checked before adopting a place.

`open_listed(path)` opens a listed file for reading. On Linux for x86-64 and ARM64 it sets
the flag that keeps an opening from waiting (O_NONBLOCK, 00004000 in the kernel's
asm-generic/fcntl.h), so a pipe put in the file's place between the caller's look and the
opening opens at once and is refused by the check below instead of holding the run until a
writer appears; reading a regular file is not changed by the flag. Elsewhere it is a plain
opening: there such a swap, made in that instant, makes the run wait (nothing is read).
On every system the opening itself happens before the check and follows links. So a device
file put in the path's place at that instant, or a link put there (or in a folder above it)
that leads to a device or a pipe anywhere on the machine, is opened, with whatever its
opening does, and then refused unread.

`opened_without_links(file, path)` checks a just-opened file before any byte of it is read.
The caller supplies an absolute path built from the canonical folder and the walked path, and
has looked at that path without following links (`symlink_metadata`: a regular file) before
the opening. A refusal is an I/O error; the caller must not read the file or pass it to a
reader.

What it compares, and no more than that:

- On every system: the opened file is a regular file, and the path, looked at again without
  following links, is a regular file. On Windows that is all.
- On Linux: the text of the link `/proc/self/fd/<n>`, which the kernel makes from the name
  the opened file has now, equals the path byte for byte. Where that link cannot be read
  (no `/proc`, or a refusal), the file is refused and not read: nothing weaker stands in.
- On other Unix systems, which have no such list: the opened file's device and file number
  equal those of the path looked at without following links.

`open_directory(path)` opens a directory for listing. On Linux it opens without following a
link in the last part (where that flag is known), reads `/proc/self/fd/<n>` and refuses
(`InvalidInput`) unless that names `path` byte for byte and the opened file is a directory;
it returns the open directory and `/proc/self/fd/<n>`, through which the directory's entries
and their metadata are read whatever `path` leads to later. A path that cannot be told is
refused. Elsewhere it returns `None`: nothing binds a reading to the directory there.

`open_bound_directory(path)` (Linux) opens a directory named through a held directory,
`/proc/self/fd/<parent>/<name>`, without following a link in the last part (refused where
that flag's value is not known), refuses anything but a directory, and returns it with its
own `/proc/self/fd/<n>`. `opened_below(file, held, relative)` (Linux) checks a file opened as
`held` joined with `relative` like `opened_without_links`, against the path the system gives
`held` now joined with `relative`: a link in `relative`, or a file outside that directory, is
refused. Elsewhere both answer `Unsupported`; callers use them only where `open_directory`
gave a held directory.

`opened_as(file, path, real_path)` is the same check with the question "by which path does
the system hold this open file" as a parameter, so the refusal can be tested where `/proc`
is present.

Shown refused by tests (Linux): a link still in place in the last part of the path or in a
folder above it; a pipe, also one reached through a link; an opened file whose name is
another; an opened file whose path cannot be told.

The comparison happens after the opening and cannot see the opening itself. Sequences known
to pass, each shown on the real functions; the list is what is known, not a proof that there
is no other:

- A link is put in the path's place (or in a folder above it), the program opens through it,
  and before the check the link is replaced by the very file (or folder) it led to, moved
  into the path. The file read is then at the listed path inside the indexed folder.
- Linux: the listed path is a name ending in ` (deleted)`; it is replaced by a link to the
  file of the same name without that ending; the program opens through it; then the link and
  that file are removed and another regular file is put at the listed path. The kernel's
  text for a removed file is its last name followed by ` (deleted)`, which equals the listed
  path, so the removed file's content is read under the listed path.
- Other Unix: a link in a folder above the file; through it a file outside the indexed
  folder can be read.
- Windows: a link in a folder above the file, and any swap of the last part that leaves a
  regular file there at the second look.

In the first two, whoever completes the sequence has moved or removed the file that is read,
which takes the right to move it into the indexed folder openly.

`no_follow(options)` prepares the opening of a file that exists by its name, for the store's
own files: on Linux for x86-64 and ARM64 it sets O_NOFOLLOW (00400000 in the kernel's
asm-generic/fcntl.h; 0100000 in arch/arm64) with O_NONBLOCK, so the opening itself fails on
a link in the last part of the path and does not wait on a pipe, and answers true. Elsewhere
it changes nothing and answers false: the caller then has only a look before the opening.
Folders above the last part are not covered: the store's files lie directly in the index
folder, whose path is the caller's choice.

`owner_only(options)` makes a file that is being created readable and writable by its owner
only on Unix (mode 0600 given to the creation, so no moment exists in which others can open
it); on Windows it does nothing, and the file takes the access list of its folder.

`same_file(file, path)` says whether a name still leads to an opened file (Unix: same device
and file number as the path looked at without following a link; a missing path is "no").
The store asks it after taking a lock through a name: the file may have been removed and
another created under the name between opening and locking. On Windows, where the standard
library gives a file's number on its volume only behind an unstable feature, the path by
which the system holds the open file (GetFinalPathNameByHandleW, which the standard library
shows in a file's debug form) is compared with the name's own final path (`canonicalize`):
equal is "yes". A file removed while open has no such path, or one in the volume's hidden
folder of removed files, and is "no". The system names an open file by the name it was opened
by, or the name that one was renamed to, also when the file has other names (hard links); a
different path is "no". A name that is not a regular file is "no". The debug form is not a
promise of the standard library: where it shows no path, or one this does not read, the answer
is "no", so a lock is refused rather than wrongly counted, and the Windows run's test of a
removed and remade name fails.

`lock_violation(error)` says whether an I/O error is Windows' refusal to read or write bytes
another handle has locked (ERROR_LOCK_VIOLATION, 33). Locks on Unix bind only those who take
them, so there it is always false. The store reports such a read as `locked`: a creator holds
the lock on its first file, and on the marker while that is the same file.

`owned::lock_held` says whether another process holds a lock file that `owned::lock` takes.
It takes the lock shared for that instant and lets it go, so a process that takes the lock
without waiting asks again before it gives up (the personal run: for up to one second).

`owned::Beside` writes a file for the person beside the name it will have: it is created new under
a hidden name, gets its name only when it is whole and on the disk, with the modified time given,
and is removed when it is dropped before. A name that is taken is refused, never written over; a
file put there by another program between that look and the renaming would be replaced on Unix.

`flush_directory(path)` opens a directory and calls `sync_all`, returning the operating
system's I/O error on failure. Windows uses FILE_FLAG_BACKUP_SEMANTICS. The store must propagate
failure rather than acknowledge publication.

`stdin_file()` safely duplicates the borrowed standard input descriptor on Unix or handle on
Windows (`try_clone_to_owned`) and returns a seekable File when its source is seekable. It
never assumes ownership of stdin itself. Helpers receive an already-opened regular file;
pipes still have their native seeking error. Duplicated inputs share their native file offset.

**Built-in document readers.** On supported Linux architectures, the ordinary and streaming
text readers and the page/image decoder install an all-thread kernel system-call allowlist
*before the first source byte is read*. They can read the original descriptor or request
pipe, write their answer and diagnostics, allocate private memory and keep their watchdog.
They cannot open another path, write a separate file, create a socket or start a process.
They still see the bytes deliberately sent to them, and a faulty decoder can still return a
bad answer or stop within its existing resource bounds. A missing policy is reported; the
program does not retry the same input without protection. X86-64 is exercised locally,
with equivalent architecture-specific rules for AArch64 and RISC-V 64. Other Linux
architectures fail closed. No administrator, daemon or persistent settings are needed.

The parent clears unrelated environment variables for all three roles. On Windows,
`jsr-confine` requests a less privileged AppContainer without capabilities (the helper that plays
a file gets five, see [Admission](../confine/README.md)), a
single-process job with kill on close, and a child process ban. The input, answer
and null diagnostic handles are explicitly listed. The only environment entries
in ordinary builds are Windows system, user profile and temporary folder paths.
The token and job are checked before the first thread runs. Direct invocations
of the internal helper protocol also go through the launcher. If Windows refuses
the launch the built-in reader reports the problem. A fresh reader retry after a
stream failure requires the same protection. This needs Windows with LPAC and
process creation policy support. No automatic downgrade for older or managed PCs.

The per-user profiles `JustSearch.DocumentReader.1` and, for what plays, `JustSearch.Player.1` are reused across runs.
See [profile storage and removal](../confine/README.md). Cross-compilation alone
does not establish the rights, compatibility or performance of this candidate.

The default path-reading CLI also uses the protected child; its older --through-helper flag remains an alias.
The optional external OCR program and model runtime are trusted separately and receive an
image of bounded grayscale pixels, not original PDF markup. An explicitly substituted external helper and “open the original”
in another application are not protected by this built-in reader policy.

`os_string(bytes)` reverses `OsStr::as_encoded_bytes()` for native path bytes: raw bytes on
Unix, validated WTF-8 decoded into Windows wide units. Invalid encoded Windows input is an I/O
invalid-data error. This preserves non-text names without unsafe conversion.

`canonical_form(path)` gives an absolute path, read as text, the form canonicalisation gives,
without asking the system, so that a folder that is gone can be compared with recorded ones:
on Windows a path starting with a drive letter gets the `\\?\` start and an upper-case drive
letter, as canonicalisation gives it (`c:\a` becomes `\\?\C:\a`); the rest of the name keeps its
case, since a gone folder's real case cannot be known; other paths (network shares among them)
and every path elsewhere are unchanged.

Tests verify directory flushing, stdin duplication, deterministic file/parent swaps, and
that the opening of a listed file does not wait (the flag on a regular file, then a pipe
with no writer).
On Windows (11, NTFS, through `tools/windows.sh -p sys`) the tests that are compiled there
run: directory flushing, input handles, `same_file` after a removal and with a new file
under the name, and the refusal of a file whose path cannot be told. Left out there: the
swap tests of `opened_without_links`, which on Windows compares the kinds of file only, and
the opening that does not wait on a pipe (Linux).
There are no guessed per-input resource bounds in this part.

## Contained programs

`contained(program, args, memory_bytes, cpu_seconds, env)` gives the command that runs a
foreign program (the cheap recognition reader) under limits the system enforces: on Linux,
util-linux `prlimit` sets the address-space (`--as`), processor-time (`--cpu`) and core-file
(`--core=0`) limits and then runs the program, with an emptied environment holding only
`env`. Without a `prlimit` program, and on every other system, it returns the reason and the
caller runs nothing: the Windows native boundary covers built-in readers only. Wall time, output bytes and cleanup are the
caller's (scans README, "Cheap first reading").

## Sealed programs

`sealed(program, args, input, memory_bytes, cpu_seconds)` gives the command that lets a program
of the system read a stranger's file (Linux only). `contained` sets the limits above, and inside
them `/usr/bin/bwrap` (bubblewrap) starts the program with namespaces of its own: it sees `/usr`
read-only, the loader's cache, `/etc/alternatives` and ImageMagick's policy, a fresh `/proc` and
`/dev` and a scratch folder of 256 MiB in memory. It has no other file, no network, no other
process, no environment (`bwrap` starts with none itself), no other open file of the caller, and cannot make further namespaces. The input is an unnamed file in
memory on standard input, which `/proc/self/fd/0` opens again; output is the caller's pipe. It
ends with its parent. No file name is involved, and no shell sees the arguments as commands. `Held` is such an input, closed to
every change, and `sealed_on` hands one to several programs in turn. `sealed_over` is for files too
large for memory: the program finds the opened file itself as `/input`, on a read-only mount of
its own, and cannot write to it, also not through `/proc`. It can read in `/proc/self/mountinfo`
where the file lies. This needs a bubblewrap with `--ro-bind-fd`.

Where `bwrap` is missing the reason is returned. Where the system refuses it (some keep
unprivileged programs from making namespaces, as we understand Ubuntu 24.04 does for `bwrap`),
it ends with an error before the program starts. There is no weaker way in either case.
`sealing_lacks` names what is missing. `never_started` tells such an error from the program's own:
it says nothing about the file, which waits.

Between the limits and `bwrap` runs a short script of `/usr/bin/bash`, because no safe call here
closes the descriptors of a child: it closes all above 2, whatever a library in the window left
open, and then opens the filter for system calls. `bwrap` applies that (`--seccomp`) right before
the program starts. It refuses the keys of the person's session, which no namespace separates,
calls into other processes, mounts, namespaces, and the parts of the kernel a decoder has no use
for (`calls` in `sealed.rs` lists them). A new socket can only be a Unix one: some other kinds,
such as VSOCK between a virtual machine and its host, belong to no namespace and would reach a
program outside. x86-64's second numbering is refused as a whole, and a
call by the numbers of another architecture ends the program. All else is let through, so this is
narrower than the built-in readers' list of what they may do. Where the filter cannot be made or
handed over, nothing runs. The memory limit counts for each process, not for all that a program
starts together. This part's tests need a working `bwrap`, one also `/usr/bin/python3`.

### Optional desktop feature

`letter` hosts a local asset-only WebKitGTK/WebView2 window and the native choosers of
a folder to search and of a place to save in. It supplies the document-association
boundary for an already validated source. It is not used by headless commands. The app controls its isolated
profile and the API remains responsible for settings, index identity and search.
