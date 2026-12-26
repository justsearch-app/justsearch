# Check runner

Run an external check suite against a committed Git version and keep its evidence in a
local store. The runner uses Python 3.13+, Git and Linux process supervision. It leaves the
source repository and the suite in place. The suite runs in its own folder and receives a
temporary shared Git clone for its builds. Keep the source objects and named inputs available
and stable for the duration of a run.

```text
python3 -I -B tools/runner/runner.py run SUITE REPO [--form NAME] [--commit REV] [--old REV] [--fresh REASON] [-- ARG...]
python3 -I -B tools/runner/runner.py forecast REPO [--commit REV] [--old REV] [--form NAME] [--json] SUITE[::ARGS]...
python3 -I -B tools/runner/runner.py report [--since UTC] [--until UTC] [--json]
```

`SUITE` is a directory. `REPO` is a local Git repository. The default version is HEAD,
with staged and unstaged tracked edits refused. Commit in a clone first or specify an
existing commit with `--commit`. Untracked files stay out of the clean copy. A comparison
requires `--old` and builds that version in a second clean copy.

A described suite appends the selected form's arguments to `command`, then appends any
arguments after `--`. An undescribed suite takes its entire command after `--` and
runs and records every time. `--fresh` takes a nonempty reason, runs the suite again,
and preserves the earlier record. An eligible request reads the most recent complete
record for its key.

`run` prints its forecast before execution. The suite and any comparison build send
their combined stdout and stderr into the run log. The final lines give the verdict,
suite exit status and record path. The `runner: ran` line names the form when one was
selected. For an answer it also identifies the actual commit, maker, time and duration
of the kept run, and includes `with own arguments` when applicable. A kept verdict
other than `passed` also prints the last 100 output lines and the whole output's path.

```text
runner: verdict failed (exit 7)
runner: answered from /path/to/record
```

A new result ends with `runner: record /path/to/record`. The runner returns the suite's
exit status even if publication fails. Configuration errors, refusals and failures before
the suite starts exit 125. An interrupted or timed-out execution exits nonzero and
publishes no result. After an interruption, whichever runner process survives stops all
processes of the run and removes the clean copy, including the old version's copy for a
comparison. The copies can remain under the temporary directory only if every runner
process is lost at once. Requests for one key in one write store coordinate through a per-key lock.

## Settings and worker stores

Set `CHECK_RUNNER_STORE` to an existing directory. Optional `config.toml` in that directory
can set the suite environment, name the private store and define refusals.

```toml
hidden_folders_file = "/path/to/hidden-folders.txt"
hidden_store = "/path/to/private-store"

[environment]
PATH = "/usr/local/bin:/usr/bin:/bin"
LANG = "C.UTF-8"
TZ = "UTC"

[[refuse]]
name = "reserved-check.sh"
reason = "Reserved check"

[[refuse]]
path = "/path/to/reserved-suite"
reason = "Reserved suite"
```

The hidden list contains one absolute folder per line. Suite, nested suite and data paths
are checked after symlinks are resolved. After placeholder expansion, the runner checks
every form and caller argument, including the value after the first `=` in a `--name=value`
argument. Spelling is resolved by the system, relative to the suite folder. An existing
path within a hidden folder makes the request hidden. If the list cannot be read, every
suite is treated as hidden. Place the private store inside a folder with the required
access restrictions. Configured refusals match a resolved suite folder or a command
argument's filename after placeholder expansion, including form and caller arguments.

When the parent of `TMPDIR` contains `.am-session`, its directory name is the worker ID.
The worker uses its own `evidence/check-records/` if that session has an evidence directory,
or `$TMPDIR/check-records/` otherwise. It reads settings from the shared store's
`config.toml` and writes only to its own store, including for hidden runs. When the hidden
list is unreadable, the worker can still use matching open shared records and reusable
data hashes. Each worker store uses the same layout and can be opened through
`CHECK_RUNNER_STORE`. Coordination is limited to one write store. Two workers writing
separate stores can independently run the same request.

## Suite descriptions

Put `suite.toml` in the suite directory. A described suite needs `command`. All other
fields are optional. This example includes a comparison and two forms.

```toml
command = ["sh", "run.sh", "{checkout}", "{evidence}", "{old_checkout}"]
results = "results.json"
cases = "/rows"
case_id = ["scenario", "case"]
status = "status"
seconds = "elapsed"
keep = ["summary.md", "logs/*.txt"]
keep_limit_bytes = 268435456
nested = ["../other-suite"]
env = ["CHECK_CASES"]
data = ["~/datasets/example"]
programs = ["target/release/example"]
tools = ["cc --version", "python3 --version"]
commit_id = false
timeout_seconds = 3600
default_form = "short"

[comparison]
build = ["make", "release"]
programs = ["target/release/example"]

[forms.short]
args = ["--only", "basic"]
env = { CHECK_MODE = "verify" }
repeatable = true

[forms.full]
args = []
```

- The command is an argument array, executed in the suite folder. In the command, form
  arguments and arguments after `--`, `{checkout}` and `{old_checkout}` refer to the new and old copies.
  `{suite}` refers to the suite folder. `{evidence}` and `{tmp}` are initially empty directories.
  `{old_checkout}` is for comparisons.
- `[environment]` accepts strings for `PATH`, `LANG`, `LC_ALL`, `LC_CTYPE` and `TZ`.
  With the table present, omitted settings are unset and `HOME`, `USER` and `LOGNAME`
  come from the system account. Git uses these settings too, with the system's default
  program search path if `PATH` is omitted. A leading `~` or `~/` in paths expanded from
  the store settings or suite description uses the system account's home. Without the
  table, those eight names come from the caller when set, and `~` uses the caller's `HOME`
  when set. In both cases, `env` forwards additional variables from the caller and the
  form's `env` supplies fixed values. The suite, tool probes and comparison build use
  these settings. The suite's `TMPDIR` defaults to `{tmp}`. Tool probes and the comparison
  build get separate temporary paths by default. A timeout covers the comparison build
  and suite command.
  The runner itself reads its own arguments and writes its messages in the caller's
  character encoding, so the same request has one key only for callers whose language
  settings are UTF-8, C or POSIX (or name a locale the system lacks, which Python treats
  as UTF-8). Under an installed non-UTF-8 locale, an argument outside ASCII gives another
  key (the request runs again) and a message outside the encoding ends the request with
  exit 125; no answer is wrong.
- Each table in `forms` defines one name. `args` defaults to `[]`, `env` to `{}`, and
  `repeatable` to `false`. Mark a form repeatable when elapsed time and machine load
  decide neither a case's verdict nor a reported result. A hang limit and a seconds
  column beside a status are compatible with repeatability.
- `run --form NAME` selects that form. Without it, `run` selects `default_form` when one
  is set. With forms present, only a repeatable form requested without caller arguments
  can be answered, and only from a matching record of that form requested the same way.
  All other form requests run and are recorded. A description without forms remains
  eligible for answers with or without caller arguments.
- An unknown form, including `--form` for a suite without forms, is refused with exit
  125 and the available names. The runner also refuses a missing selection when forms
  exist without a default, an invalid `default_form`, and forms with identical `args`
  and `env` that disagree on `repeatable`.
- `nested` names suite folders (or files) and `data` names files or directories; `~` is
  expanded and a relative entry is taken from the suite's resolved folder, where the
  command runs (a relative suite argument starts from the caller's working directory and
  must name a folder). The system decides what a spelling names: the runner stats the
  exact spelling, resolves it strictly and requires both to be the same device and inode;
  the key holds the resolved path. A spelling that fails this (missing, a missing folder
  before `..`, a trailing slash after a file, no search permission) is refused with exit
  125 before the `tools` probes, the comparison build and the suite command start (Git
  has already resolved the commit). A file the runner must read to hash it but cannot
  read is refused with exit 125 as well, after the probes and before the comparison build
  and the suite command. Inside named folders, a link the walk visits and the system
  cannot resolve (dangling, or a missing folder before `..`) enters the key as its name
  and target text and is not followed; its best-effort resolved path is still checked
  against the hidden list. Exception: in a suite or nested folder, a link named `*.pyc`
  whose target lies behind a folder without search permission can make the request exit
  125 before it is recorded. Suite contents are hashed recursively including names,
  excluding `__pycache__` and `*.pyc`. A data file's hash is reused, without reading its
  bytes for that hash, while a stored hash for its resolved path has the same size,
  modification time, status-change time, inode and device; the same file is still read
  where it is also part of a suite folder.
- `tools` supplies version commands, tokenized with shell quoting and executed directly.
  The key incorporates their output, the runner's Python version, the command with its
  appended arguments, the forwarded environment, suite and data hashes, and the Git
  tree for each requested version. With `commit_id = true`, commit IDs also enter the key.
- `results` is relative to the evidence directory. `cases` is a JSON pointer, defaulting
  to the document root, for a list or an object of case objects. `case_id` joins the named
  fields with spaces. The default ID is the object key or list index. Status defaults to
  the `status` field. `pass`, `passed`, and `ok` count as passed. `fail`, `failed`, and
  `error` count as failed. Other values and missing statuses count as unverified. Matching
  is case-insensitive. Use `seconds` to name a field containing elapsed seconds.
- `keep` gives relative evidence globs. `keep_limit_bytes` limits the cumulative size
  of the results and selected evidence, in that order, then by filename. It defaults
  to 256 MiB. Output is captured separately and in full. The runner copies evidence as
  regular files and ignores links that leave the evidence directory.
- `programs` names executables relative to their respective checkout. The build profile is
  the name of the folder holding the executable, or the name of that folder's parent when
  the folder is named `examples` or `deps`. The rule depends only on the executable's path.

## Store layout

`records/<key digest>/<UTC end>-<unique ID>/` holds one immutable result. The runner
publishes the directory atomically after completion. Damaged records produce a warning
and a new run. `output.txt.gz` contains the combined output, and `files/` contains
retained evidence at its original relative paths. `record.sha256` verifies `record.json`,
whose fields are:

| Field | Contents |
| --- | --- |
| `schema` | Record format version |
| `key` | `tree`, `old_tree`, optional exact `commit_id` and `old_commit_id`, input path and digest lists `suites` and `data`, `command`, `env`, `tools`, `runner_python` and key `schema`. Named requests also include `form` and `own_arguments`. With store environment settings, `env` includes `{tmp}` as the default `TMPDIR` value. |
| `suite`, `form`, `own_arguments`, `hidden` | Resolved suite path, selected form name or null, whether caller arguments were given, and visibility |
| `invocation` | Digest used to match forecast history for the suite, command, comparison mode and, for a named form, its name and `own_arguments` flag |
| `commit`, `old_commit` | Commits used in the clean copies |
| `started`, `ended`, `seconds`, `load_before`, `load_after` | UTC timestamps, elapsed seconds and 1-, 5- and 15-minute load averages |
| `started_by`, `maker`, `fresh_reason` | Local username, worker or outside-worker label, and optional reason |
| `exit`, `verdict`, `case_counts`, `cases` | Suite exit status, aggregate verdict, counts by status and individual cases with their original status and elapsed seconds, longest first |
| `programs`, `old_programs` | Program paths, build profiles and SHA-256 hashes, with null values for missing programs |
| `inventory`, `omitted` | Stored paths with file identity and SHA-256, and over-budget evidence paths with size and SHA-256 |
| `output_tail_offset` | Byte offset of the gzip member containing the last 100 lines |

The verdict is failed if any case failed, unverified if none failed and any were
unverified, passed if every reported case passed, or no cases if none were reported.
The suite exit status is recorded independently.

`requests/` contains immutable accounting entries for executions and answers, with
`form` and `own_arguments` recorded for each request.
`locks/` contains coordination files. `data-hashes/` contains reusable data file hashes.
Stage 1 records use `form` for their invocation digest. They remain eligible as
unnamed records for matching answers and timing samples. Stage 1 request entries
count under the null form.

## Forecast and report

A forecast takes a list of directory paths. Append `::` and one shell-quoted argument
string to a path to select arguments, for example `'/path/to/suite::--case "one case"'`.
`--form NAME` forecasts the selected form. Without it, the forecast lists every form.
An open row includes the form and its state. `kept` shows the end date, maker and verdict.
`to run` and `always runs` show timing estimates when available. Forms with caller
arguments show `own arguments: always runs`. A described suite without forms shows
`no forms stated`. A hidden suite gets one anonymous row that says whether a kept record
exists. A run estimate shows the last three runs for the same invocation, with their
seconds and load averages. The total sums available means and counts requests without
history. JSON provides `suites` and `total`, with `form` and `own_arguments` on open rows.

The report groups requests by suite, form, username and worker session label. It includes
seconds of execution, including for forms that always run, seconds waiting for a matching
run, and the duration of each counted kept result. The
sum of those kept durations is the estimate of time not spent. A nested suite's time is
included in its outer invocation. Bounds filter by request end time, starting at
`--since` inclusively and ending before `--until`. Use UTC timestamps such as
`2026-01-01T00:00:00Z`. JSON provides `groups`, `bytes_on_disk` and `note`. A group's
`form` is null for unnamed requests. Its `own_arguments` is null when entries differ
or a legacy entry lacks the flag. Store
size uses allocated blocks of the stores readable by the request. Runs started without
the runner are not seen.
