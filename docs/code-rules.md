# Code rules

Each rule has its reason, so that a later reader can test the rule against it: **decided** (the
maintainer's choice; only the maintainer changes it), **evidence** (named; show it wrong or
outdated and the rule is open), or **not recorded** (the reading given is a guess). A rule found
wrong is changed by proposing the change, not by departing from it in a task. Ids such as
`a12e717` in this repository name versions of its earlier, unpublished history.

1. One Cargo workspace for product parts. The native programs `programs/jsr-ocr` and
   `programs/jsr-embed` and their shared runtime `programs/model-runtime` are standalone.
   Every workspace dependency is declared once in the root list with its reason under
   [Dependencies](dependencies.md).
   *Evidence:* the three experiments this started from each carried their own copy of their
   libraries; two teams building with agents say they keep dependencies few so that they can be
   read (a preference, not a measurement). One list gives every part the same version and
   makes an addition one visible line. It shows what was chosen, not what comes with it: on
   2026-11-13 the 7 declared libraries brought 28 into the program (rule 7).
2. Only `crates/confine` may use `unsafe` in the workspace. Its `src/native.rs` owns the Windows
   calls for launching confined processes, `src/media.rs` those for reading a video or recording
   inside of one with the media parts of Windows, and `src/page.rs` those for ending a page of the
   window that no longer answers, for bringing the open window forward when JustSearch is started
   again and asking whether it is in front. Beside them `src/memory.rs` holds one call for Linux
   (`mallopt`): the window gives the memory of a large file back once it is closed.
   The standalone `jsr-ocr` and `jsr-embed`
   use the shared runtime, where only `programs/model-runtime/src/native.rs` may use
   `unsafe` to own the native library and its C API handles.
   *By reasoning; the session's choice:* the program reads files from anyone, and without
   `unsafe` its own code cannot corrupt memory (the libraries it uses are outside this rule,
   and several contain `unsafe`). Price: files cannot be mapped into memory, and an index too
   large for memory is read in pieces instead; how much slower that is has not been measured.
   Open again when it is measured as too slow, or when a part needs a system call the standard
   library lacks; `unsafe` then goes into one named part.
   `mallopt` is the maintainer's exception of 24 December 2026, after measuring: a
   window that had opened a large file 15 times held 257 MB, with the call 64, and the standard
   library has no way to say so.
3. No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `unreachable!` outside tests. A
   state that should be impossible becomes an error that names it, never a value put in its
   place.
   *Evidence, thin:* the experiments had 6, 12 and 113 places that crash instead of reporting an
   error; one unreadable file must end as "failed", not end the run. By reasoning: where
   crashing is forbidden, the short way out of a case that "cannot happen" is a default value,
   which gives a wrong index with no sign of it.
4. Each part has its description (README.md) and its own tests on small stored or built inputs;
   its tests pass alone. The description holds what the code cannot show: what the part
   promises the others (what goes in, what comes out, its errors), the limits and gaps chosen
   on purpose with their reasons, and the format of anything it keeps on disk. It does not
   retell the code.
   *Evidence:* in the maintainer's records agents spent most of their time checking, not
   writing; a part checked alone is checked in seconds. By reasoning: code shows what a part
   does, not what it is meant to do or what was left out on purpose, and a retelling goes
   stale with nothing to check it. The description is what a rewrite is held to; no part has
   been rewritten from one yet.
5. Tests depend on no clock, timing or network; the suite gives the same result twice.
   *Evidence:* in the maintainer's records 104 of 234 failed check rounds found nothing wrong
   with the change, 15 of them from machine or flaky checks (sandbox limits and lost runs were
   larger, 21 each); reruns classed as flaky or environment-related delayed 5 of 11 sampled
   changes.
6. Input from files is bounded from the first version: size, depth, time, output length. The
   folder walk does not follow links. Each bound's value stands in the description of the part
   that owns the bound, with its source or marked as a guess. A file that reaches a bound is
   reported as failed or as cut short, never counted as read in full.
   *Not recorded; reading:* files and folders come from anyone, so none may make the program
   run without end, use memory without end, or reach outside the folder it was given. Text cut
   short and counted as read is a search miss nobody can see. No value has a source yet: one
   would be tied to the file (a multiple of its size) or measured on the public collection.
7. Reported, not capped: lines per file and per part (product code, tests and tooling apart),
   the libraries compiled into the program (those the declared ones bring with them included),
   the time of each check per part, speed and memory. The delivery of every change
   to the code states them, for the checks it runs, beside the previous figures. Speed and
   memory are stated by a planned release.
   *Decided:* fixed caps were rejected because lines are a poor unit and every number offered
   was a guess; reopened by a number with a source. Tooling is counted apart because that is
   where the earlier JustSearch grew most. Beside the previous figures, because a printed figure
   with no named reader can be ignored.
8. Parts are in layers, and a part depends only on parts in lower layers: `record`, `confine` (lowest);
   `sys`, `tokenize`, `embed`, `pdf`, `office`, `wordindex`, `render`, `pictures`, `places`, `recognize`, `runner-transport`; `extract`, `store`, `scans`, `meaning`, `look`, `listen`, `walk`; `settings`; `engine`; `api`; `jsr`
   (highest). `record` holds the lasting form of the costly records and every part that writes
   or reads such a record depends on it. `runner-transport` serves `scans`, `meaning`, `look` and `listen` and
   owns their runner processes and framed pipe exchanges. The shared native model runtime
   sits outside the workspace, below the two runner programs.
   *By reasoning, not measured:* a change needs only the checks of the changed part and of
   those that depend on it, so the cost of checking one change stays steady while the project
   grows. Cargo already refuses circular dependencies; the layers add a fixed place for every
   part and no dependencies inside a layer. A part that everything depends on undoes it: every
   change to it runs every check. Two teams that built large Rust projects with agents split
   them into many independent parts after compiling came to dominate their time.
9. The `store` owns writes inside each index folder. The `settings` part owns the settings
   place. A personal `run` owns its run place, the data place's marker, and `indexes.json`.
   The models part will own the models place. `jsr programs` owns the folder of installed programs.
   The window's `shelf/folder` owns a Space saved as a folder: only new files, in a new folder at the place
   the person chose. `sys` supplies file primitives to these owners.
   Outside tests, every creation, rename or removal of a file goes through its owner.
   *Evidence:* in the earlier JustSearch, of 34 recorded cases where a larger redesign was skipped or cut,
   the largest group (13) was in taking files in, where text came from and recovery, and about six of
   those came back later. Here each store of saved state has one owning part, and the folder being
   indexed belongs to someone else.
10. Outside tests there are no calls specific to one operating system, except in the part
    `sys`, which holds them and nothing else.
    *Evidence:* in the earlier JustSearch, failures first seen on the other operating system in
    hosted CI were a repeated cost.

How each is checked: `tools/rules.sh` enforces what a script can of rules 1-5, 8 and 9 (all parts
and every test twice by default, affected parts' tests once with a commit argument). It prints lines, the test time per part
and the number of libraries in `jsr`'s normal dependency graph for the host, including the
declared external libraries and what they bring, for rule 7. `tools/planted.sh` prints fault
time per part; the fast check and planted faults print their totals.
The slow checks print their total time, and the parts' tests run damaged and hostile files
against rule 6. The independent check reads the
code against all ten. For rule 8 the script reads every part's normal, dev, build and target
dependency tables (renamed dependencies included) and rejects unplaced parts and dependencies in
the same or a higher layer; `tools/rules_self_check.py` accepts a clean temporary copy and
rejects planted breaches, and the fast check runs it on full checks and when `tools/` changes.
For rule 9 the script finds only the usual spellings of a file change outside its owner. No script
checks rule 10. Checks that read the Rust text for file changes and for system-specific code were
tried and, at each of four independent checks (2026-11-16), missed other spellings of the same code
or took test code for product code; so both rules still rest on the independent check's
reading. No script yet checks the second sentence of rule 3 or sets figures beside earlier ones.

## Considered and not made a rule

Ideas likely to be proposed again that no reason above already answers, each with why it was
left out and what would reopen it. Not a list of forbidden ideas.

- **"Keep the line count as low as possible."** An agent told to minimise lines writes dense
  code, drops error handling, thins the tests or pulls in a library. Kept instead: where
  behaviour and checks are equal, the smaller solution is preferred.
- **A lint against unchecked indexing** (`clippy::indexing_slicing`). It would make the readers
  much longer for little gain: a panic from a bad index is caught once per file at the
  extraction boundary, counted and reported, and the damaged-file runs must show none. Reopened
  if those runs show such panics.
- **A check that fails on time,** as a fixed bound or as a multiple of a stored figure. Clock
  time depends on the machine's load, every number offered was a guess, a time limit can be met
  by thinning the checks, and no frontier team read for this describes one. Reopened by a
  measure of checking work that does not depend on load, with a number that has a source.
- **Fixed limits on speed and memory** (500 MB peak memory, 10 ms and 50 ms per search, 2 s for
  a re-run with nothing changed). Set on a folder of 367 files with no recorded derivation;
  they say nothing about a large folder, and clock time depends on the machine's load. Reopened by a number with a source.
- **A part's description written before its code.** No reason for the order was recorded and
  nothing can check it afterwards.
