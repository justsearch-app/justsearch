# Runner checks

Run from the repository root with Python 3.13 or later:

```sh
python3 -I -B tools/runner/checks/run.py
```

The harness exercises the public CLI and documented record paths. It creates a new Git repository, suite, store and private temporary tree per scenario under TMPDIR. It uses Git, a POSIX shell and Linux process status for descendant checks. It needs no host check store or suite. Failed scenarios return a nonzero status. Synthetic suites build small files and coordinate asynchronous requests using marker files and process groups.

The checker searches metadata for evidence without assuming record field names. For maintainer review once the README describes the metadata and report formats, use the fixtures in S1, S14 and S15 to verify precise attribution:

- S1's metadata should associate the start and end, elapsed seconds, before and after load, exit status, all key inputs and executable build profile with the one observed request.
- S14 makes four runs in one invocation form with delays of roughly 0, 0.74, 1.85 and 3 seconds, and then one short run in an unrelated form. The forecast should use the three latest samples of the requested form and identify their load and the total number to run.
- S15 makes one run, one waiting cache response and one immediate cache response. The named nested script executes once. Verify the measured run, wait and avoided-time values, attribution, and disk usage through the documented output. The automatic assertions check the headings, report window, case routing, and a real nested invocation.
- S9 verifies one store's concurrency and checks the description for the scope note. Review its wording for the cross-store limitation.

Additional cases cover restored mtime with changed input bytes, ignored Python cache files, an evidence symlink, an unreadable hidden-list file, worker storage with and without an evidence directory, and loss of a record's compressed output. The crash checks cover an imposed deadline and SIGKILL of the runner process. A host interruption needs a controlled host run.

## Named forms and caller environment

The same command also runs S19–S26 and HiddenRead. S19 uses different environment
values for four simulated callers, two with worker markers. It checks the
comparison build and the tool probe as well as the suite. S20–S25 exercise
default and explicit forms, own arguments, validation and accounting. S26
uses relative paths, placeholders, symlinks and option values. HiddenRead
uses Linux inotify through Python's standard library to detect data reads
without changing the file identity. The actual builder and verifier sessions
are a separate system check.

The Stage 1 cases and fixture are unchanged. The harness adds the Stage 2
cases to the existing command and retains one result line per scenario.

S19_own_lookups (added after the first verification of stage 2) covers S19's neighbours: with the store's `[environment]` stated, the runner finds the programs it starts itself (Git) on the stated search path, and `~` in a named data path means the account's home, whatever the caller's `PATH` and `HOME`.
