# jsr-walk

`Walk::new(root, marker_name, marker_prefix, bounds)` opens a directory and returns an
iterator of `Event`s. File paths are relative component vectors of `OsString`, without
lossy text conversion; size and the exact `SystemTime` modification time accompany each
regular file. Entries are compared by `OsStr::as_encoded_bytes()` (raw filesystem bytes
on Unix, the standard library's lossless encoding on Windows). Depth first traversal
compares components independently, equivalently joining them with zero bytes. Directory
notices precede their contents. No link is followed, including a marker that is a link.
Special files are ignored. Hard links at different paths are separate places.

Windows takes type, size, modification time and attributes from the directory
listing. An offline, recall-on-open or recall-on-data-access file is reported
as offline and its contents are never opened. The walk skips a directory marked
recall on open and enters no junction or mounted directory. Windows can list an
old size and time after a write through another hard link. Personal runs catch
that change when the file's fingerprint comes due. Linux still asks for metadata
once per entry.

Only marker prefixes are opened as file contents. A regular marker matching the supplied
prefix excludes its entire directory and emits `Excluded`, even at the root. An unreadable
marker makes that directory incomplete rather than risking indexing an index directory.
A short or different marker does not exclude anything. A root open failure is an error;
an empty root yields no events. Subdirectory, metadata, marker and partial listing errors
are `Incomplete` events with the affected path and original error. The caller must preserve
previous places below an incomplete path, including an entry whose metadata vanished.

`Bounds` defaults (guesses): depth 64 directories below the root, 10,000,000 directory
entries over the entire walk, counting links and special entries too. Zero is allowed.
A reached bound emits `Bound`, never a claim of completeness. A partial directory's known
entries are still sorted and yielded; directories subsequently encountered without entry
budget emit their own bound notice. Depth excludes subdirectories beyond the limit, not
files at the limit. Marker reads use at most `Bounds::marker_read_bytes` bytes at once (default 4096, a
guess; zero is invalid); tests set two bytes to exercise chunk boundaries. Storage for
comparison is no larger than the supplied prefix. There are no time bounds or clocks in this part.

One directory is sorted at a time. Storage retains only entries pending at each ancestor
and the current directory (at most depth times the widest directory), plus path components.
`statistics()` reports directory entries read and the peak count retained, for deterministic
cost checks. No files or persistent formats are written.

Filesystem changes during a walk can produce an incomplete event or a mixed snapshot.
`Walk::new` reads every directory through its path as the caller spelled it (relative paths
and plain drive paths included) and compares nothing. `Walk::checked(root, ..., opened,
child)` is for a root given as canonicalisation gives it (the engine's recorded folders) and
opened by the caller as `opened`. Each subdirectory is opened by `child` from the `Opened`
directory above it and its intended path. `Opened::Bound` names an opened directory itself
(on Linux `/proc/self/fd/<n>`): its entries, marker and entry metadata are read through that
path, so a later swap of its name or of a folder above cannot put another directory's
listing in its place. `Opened::Unbound` is read through the intended path, which is
canonicalised again after the listing and must be itself; that cannot see a swap undone
between the listing and that look. A refused or failed opening or listing, or a failed look,
makes the directory `Incomplete`, so the caller keeps its previous places and infers no
absence from it. One opening per directory, held while its entries are walked: descriptors
are at most the depth of the current path. None per file. The engine rechecks opened files.
This part issues no operating-system-specific calls.

The additional B1 marker-root case is in `tests/walk.rs`; this part needs no process slow check.
