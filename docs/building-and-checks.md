# Building and checks

For developers.

## Building the window

You need Rust. On Linux also a C compiler and the development files of GTK 3 and WebKitGTK 4.1 (on Ubuntu `gcc`,
`libgtk-3-dev` and `libwebkit2gtk-4.1-dev`). All libraries lie in `vendor/`; nothing is fetched.

```sh
cargo build --offline --locked -p jsr --bin jsr --bin jsr-run
cargo build --offline --locked -p jsr --features letter --bin letter
./target/debug/letter --profile /absolute/trial
```

The profile is a folder of your own for the trial (on Windows `.\target\debug\letter.exe --profile "C:\Letter trial"`);
settings and index stay in it. Choose only some sample documents.

The window is the optional `letter` program for Linux and Windows. On Linux it uses GTK 3 and
WebKitGTK 4.1. On Windows it uses WebView2, already required at runtime; a GNU Windows build
must have the matching architecture's `WebView2Loader.dll` next to `letter.exe`. No runtime or
model is downloaded. Keep `jsr` or `jsr.exe` next to the window program. Build the two apart as above:
built in one command, `jsr` takes the window's libraries along. On Windows it then can't read a single
file, because a reader starts without the person's rights and may not open a library lying beside it. Without `--profile`,
the portable profile is created next to the executable.

The window's sentences stand in its scripts in English: `t('Show {n} more',{n})`, `many(…)` for a number,
`told(…)` for what the Rust side says. Each other language is one file, for example
`crates/jsr/src/bin/letter/language/de.js`. Whoever writes or changes a sentence there writes it in every
language in the same change, whole and never glued of pieces, and looks at it in the window
(Settings, Look, Language). `checks/language.cjs` names what is missing. The command line and what
assistants are told stay English.

## Installed profile for packaging tests

To build what a person installs, see [packaging](../packaging/README.md). The two commands above build search by
words and names; the downloads for scans, meaning, pictures and recordings need two more programs and the model
runtime, which packaging adds.

Launch `letter --installed` from a dedicated program directory.
The two commands above build `jsr`, `jsr-run` and `letter`. Use `jsr --installed search mine <words>` or
`jsr --installed mcp` to use the same personal index; `jsr --installed folders`
shows its folders. The first installed launch starts with an empty profile;
nothing is imported and earlier setups stay in place. It does not install
software or enable scheduled runs. The profile does not depend on the program
path. Registered schedules do: keep that path stable, or turn scheduling off
and on again after moving the programs.

See [profile locations and launch options](../crates/jsr/README.md#installed-profile).
The portable window and `--profile` continue to work separately.

## Checks

Start with the tests. They need no network, no model and no file from outside this repository:

```sh
cargo test --offline --locked
cargo test --offline --locked -p jsr --features letter --bin letter
```

Without `--no-fail-fast` Cargo stops at the first part with a failing test. On Linux six tests named
`sealed::tests::...` fail where `bubblewrap` is missing or not allowed to work, as on Ubuntu 24.04.
Everything else runs without it. On Windows `a_file_onedrive_keeps_in_step_is_no_link` fails, because Windows
hides the mark it makes; the program is not at fault.

GitHub runs the same two commands for every pull request, on Ubuntu and on Windows, there
without that one test (`.github/workflows/check.yml`).

The rest of this section is how changes are checked here before they are kept. It needs more
programs; [Data](data.md) lists them. Commands with a `<commit>` or `<base>`, `tools/runner` and
the installer builds need a Git checkout. From an unpacked archive, first run
`git init && git add -Af && git commit -m start` (with `-f`, as ignore rules inside `vendor/` would
leave three needed files out).

Run from the repository root. Reuse a build directory between edits. For concurrent
work use separate checkouts and build directories. A different feature build can
replace the program under test.

- **Development.** Run the relevant test file, for example
  `cargo test --locked --offline -p jsr --test cli`. For one deliberate fault,
  `python3 -I -B tools/checks.py fault thai-mark-joins` runs every ordinary registration
  with that name. Check that the intended cases actually ran.
- **Local integration.** Use the commit you started from as `<base>`.
  `python3 -I -B tools/checks.py select <base>` previews affected parts. Run
  `tools/check.sh <base>` on an isolated snapshot for every change, whatever it touches,
  including saved data and interrupted runs. Run each planted fault the change adds, or whose
  test it touches, by name. The command above does that for the ordinary table in
  `tools/planted.sh`. For a line under `side_by_side JSR_LETTER_PLANT search.cjs` in
  `crates/jsr/src/bin/letter/checks/plants.sh` it is
  `sh crates/jsr/src/bin/letter/checks/plant.sh JSR_LETTER_PLANT search.cjs <log file> "<that line>"`,
  which prints "failed as planted" if the test catches the fault. For a line under
  `tools/checks.py built ...` in the same file, give that command only this line. For all others run the command
  written in these two files (`node`, `cargo test` or `python3`) with the fault and test filled in.
  That test must fail.
  `tools/planted.sh <base>`, all of them, runs once a day at most on the joined version, with
  the last version that passed it as `<base>`, and always on the exact program before an install.
  `tools/check.sh` without a commit goes with it each time: only there every test runs twice.
  Add the slow sample (`tools/slow.sh`) of the parts you edited where a
  part's run takes under about ten minutes.
  Require independent evidence for changed behavior, affected dependencies, regressions
  and safety before integrating. Record failures against the tested commit and reopen
  affected decisions. Use full coverage if scope is unclear.
- **Planned release.** The Windows run, full slow checks, clean-machine and installer
  trials, and any other check adding over about ten minutes wait for a planned release.
  They don't hold up integration. Note what a change leaves open for them. Until they pass
  on the release candidate it counts as unverified there. Run one earlier only on request or
  before an act on real data that can't be undone. For a release, omit the base from
  `tools/check.sh` and `tools/planted.sh` and complete the full applicable suites on the release candidate.
  Local integration alone gives no release clearance.

- **Fast check**: `tools/check.sh` checks every part. `tools/check.sh <commit>` checks tests of
  parts changed since that commit, including staged, unstaged, untracked and deleted files,
  and their dependents from Cargo's offline graph. An edit to the root `README.md` adds
  no Rust tests; an edit under `docs/` selects every part. Pure additions to the ordinary fault table in `tools/planted.sh` select
  the named parts and their dependents. Other changes outside `crates/<part>/` select
  every part. It prints the selected parts and reasons. A clean tree against HEAD selects
  no affected parts. The reader version guard and standalone tests still run.
  Full checks and edits to the selector or its self-test also exercise an
  isolated Rust workspace with `python3 -I -B tools/checks_self_test.py`.
  The test programs of all selected parts run side by side, up to six at a time. With a commit
  each runs once. Without one each runs twice, and every test must end the same both times.
  With a commit, a program that passed today is not run again while nothing it can meet has
  changed: its own bytes, the programs built beside it, any file under `crates/`, the day, the
  system's packages, the variables that steer it. Passes are kept in `target/passed`, so they
  count for this checkout only. The window's files are left out for every program but the
  window's own: no other reads them. A change to the window alone thus runs its tests and
  hardly any other. All failures are told at the end, not only the first.
  The window's tests, and those its feature brings into `sys` and `settings`, run whenever
  their part is selected, so the check needs the window's system libraries.
  No test gets a display, the session bus, the real runtime folder or the real home folder.
  What tests write stands in memory (`/dev/shm`, if 4 GB are free there): they save so often that on
  the disk they mostly wait. The three programs that look at the disk itself always have theirs on it. Without
  a commit every test runs once on the disk and once in memory; what only the disk run finds, only another such
  run settles.
  The check runner's own checks (`tools/runner/checks/run.py`) run on full checks and when
  `tools/runner/` or `tools/check.sh` changes.
  Clippy (warnings as errors), code rules, Windows compilation and `cargo fmt --all --check`
  always cover the whole workspace with the window. It prints test time per part and total check time,
  lines and the program's library count. Times are reported, never capped. Beside the total it
  prints the usual time of checks that reach about as far, from the past week and from two to
  four weeks ago, each once three such runs are known. Other work on the computer counts in. Passed
  runs are kept in `$JSR_DATA/check-times.tsv` if that folder exists.
- **Windows run**: `tools/windows.sh [-p <part>]...` builds the test programs for Windows
  offline and runs them in a throwaway copy of a local Windows 11 machine (QEMU/KVM, no network,
  no display); it prints a line per test (passed, failed, left out with the reason) and ends
  with exit 0 only if every expected test passed (1 a test failed or did not run, 2 the machine
  or run is broken, 3 not run: memory, disk or another run). Tests compiled for Unix
  only, `#[ignore]` tests and those in `tools/windows/left-out.tsv` (they need Python) are left
  out. Run it for a planned release. The fast check compiles everything for Windows, the
  window included, but runs nothing there.
  `tools/windows.sh build <install image>` installs the machine unattended from the ordinary Windows 11 image (unactivated, no account; about 10
  minutes) into `JSR_WINDOWS_DIR` (by default `~/justsearch-data/windows`). It starts only
  with 10 GB of memory free on the host and, if there is one, in the systemd user slice `agents.slice`
  (inactive file cache counted as free), and stops the machine when memory runs short. One
  machine runs at a time whatever the folder: the lock and the record of such stops are in
  `~/.local/state/jsr-windows/`. A whole run takes about 3 minutes of machine time.
- **Planted faults**: `tools/planted.sh`, or `tools/planted.sh <commit>` for the same affected
  parts. Each selected part with faults builds its planted tests once. Each fault must
  name exactly one test in that part. It runs in a fresh process and must fail. A passing test, missing test, other test's failure or build failure fails
  the check. Up to six run side by side, beside the same tests without a fault, which must pass.
  Faults of one test, and of tests that take turns by a `static Mutex<()>`, follow each other. A
  test that fails without a fault, or misses its fault, beside the others is tried alone, and that
  decides. A shared port, folder or variable needs a name of its own in each process, as a lock
  holds only within one. No test gets `DISPLAY` or `WAYLAND_DISPLAY`. The window's native faults
  run the same way in `plants.sh`, by `tools/checks.py built <part> <options of cargo test>`.
  Like every test build they leave out debug information and incremental files (`[profile.dev]` in
  `Cargo.toml`): most of what they wrote to the disk.
  It prints each fault and its failing test, time per part and the total
  for ordinary faults. The separate structural, standalone and telemetry
  checks follow even when no workspace parts were selected.
- **Affected slow checks**: `tools/slow.sh <empty temporary folder> [<commit>] [--full]`
  uses the fast check's part selection and reasons (without a commit, every part). Each part
  with `crates/<part>/slow/run.sh` runs in a fresh subfolder, a sample by default or full counts
  with `--full`. Parts without a slow check are named; all selected checks run even after a
  failure. It prints their output, time per part and total, and fails if any part fails.
  The `--full` run belongs to a planned release. The checks make their own files in the
  temporary folder. Costs are printed as figures only, never capped.
- **A slow computer**: `python3 -I -B tools/slow_computer.py <folder with jsr and jsr-run>`
  (Linux, strace, about five minutes on a release build) counts what everyday work costs with
  40,000 files: files looked at, files opened and processor time, for the state and for a check
  where nothing changed and for taking most files out of the collection. Counts are the same on a
  fast computer as on a slow one. Run it when a change touches the store, the walk, a run's
  bookkeeping or the state. It fails above the limits written in it. On 27 December 2026 version
  0.9.0 took 111 s of a core and 4.5 million opened files to take the files out; the version that
  brought this check takes 11 s and 1,435.

### Measures of the slow check

Three measures need a release build of `jsr` and a folder of ordinary documents. Use copies of your
own or any public collection; the tools only read it. The letters are the ones the tools name.

```sh
jsr index <folder> <index>
python3 -I tools/make_queries.py <jsr> <index> 1 100 > queries.txt
python3 -I tools/oracle.py <jsr> <index> queries.txt report.json      # C
python3 -I tools/changes.py <jsr> <folder> <work folder> 1 30         # D
python3 -I -B tools/killtest.py <jsr> <folder> <work folder> 1 100    # E
```

Two further measures, how much text is read and how good the answers are, compare with stored
readings and judgments of document collections that can't be passed on. They are not in this
repository, and neither are their tools.

C. **The engine against an independent ranking** (`tools/oracle.py`): BM25 recomputed in Python
   from `jsr dump`, per field (`name`, `body`), k1 = 1.2, b = 0.75,
   idf = ln(1 + (N - df + 0.5) / (df + 0.5)), N and df over live files, exact field lengths, the
   sum over distinct query words and both fields; quoted words must also appear as a phrase in one
   field; ties by path; at most 32 distinct query words, chosen for a longer question as
   `crates/jsr/README.md` says (question frequency times text-field rarity over live files,
   quoted words first, the first 256 distinct words considered). Same first 10 in the same
   order, every score within 1e-9.
D. **Re-runs pick up changes** (`tools/changes.py`): a seeded mix of added, changed, touched,
   removed, renamed, emptied and damaged files, then a re-run; the index must equal a fresh index
   of the final folder (records, words with positions, first 10 for every query). Seeds run in worker processes; `JSR_SEED_WORKERS`
   sets their count (default 4; use 1 for sequential seeds).
E. **Kill safety** (`tools/killtest.py`): SIGKILL at seeded random moments during a first run or
   a re-run; after each kill `jsr check` passes, `jsr search` runs, every file in the index is a
   version that existed during the run, nothing reported committed is lost; at the end the index
   equals a fresh one. The old form's stand-in for power loss (cutting or removing files gained
   since a report, based on its `finished` file) is skipped for the new store: data are flushed
   before names are published. Store's disk model covers unsaved writes. One changed byte in a
   file holding a live record makes check report damage; search either detects that damage or
   returns the correct answer from bytes it verified.
   `JSR_SEED_WORKERS` sets the number
   of seed worker processes (default 4; use 1 for sequential seeds).
H. **The [code rules](code-rules.md)** (`tools/rules.sh`).
