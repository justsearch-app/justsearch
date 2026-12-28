# How JustSearch works

For developers. JustSearch is written in Rust. An earlier program of the same name was written in
Java. Only features were taken over from it, no code and no structure: this one does not open its
indexes, databases or settings and keeps none of its interfaces.

The commands are described in full in the [command reference](../crates/jsr/README.md).
See also [building and checks](building-and-checks.md), [code rules](code-rules.md),
[dependencies](dependencies.md) and [data for the checks](data.md).

## What the engine does

The window, the command line and AI assistants use the same engine. It lists every
regular file, preserves text by fingerprint and reader identity, runs readers in bounded fresh
helper processes and answers from one committed snapshot.

- `jsr index <folder>... <index-dir>`: reads every kind of file the
  [extract reference](../crates/extract/README.md) names and lists all other regular files with
  distinct outcomes; reuses stored content after moves and copies.
- CSV, TSV, JSON and JSONL (`.jsonl` or `.ndjson`) are indexed, including supported
  ZIP members and EML, MBOX and MSG attachments. CSV and TSV produce tab-separated rows.
  JSON and JSONL are read as plain text with their string escapes decoded.
  Databases are found by name only. Reader details and format limits are in the extract reference.
- `jsr search mine '8742 renewal'` searches filenames and content together.
  A partial invoice number in the filename can help a document mentioning renewal
  move up. Identical recorded copies share one result. Add `--locations` to see
  their individual paths. Similar documents remain separate. Use [mixed results](../crates/jsr/README.md#finding-a-file) for the
  JSON form and limits.
- `jsr names mine 'cliffside falcon 8742 .txt'` finds files by fragments of their
  recorded path and filename, even while text is waiting or unavailable. Use an
  index directory in place of `mine` for a named index. See [filename search](../crates/jsr/README.md#filename-search).
- `jsr search <index-dir> <query> --words`: words and quoted phrases, BM25, exact coverage, record
  identity and compact citations from the stored text. Citations use up to 1,280 bytes of the
  working budget within the 4,096-byte JSON hit ceiling. Exception details are in the
  [command reference](../crates/jsr/README.md).
- `jsr index <folder> <index-dir> --meaning-model <folder> --runtime <library>` keeps passage
  vectors after recognition and publishes one code row per vector group with its served place.
  `jsr search <index-dir> <query> --meaning --meaning-model <folder> --runtime <library>` walks
  the codes in one commit and scores the selected vector groups exactly. Add `--exact` to score
  every served group. Answer metadata gives `ranking`, `ranking_reason` and `code` counts.
  When meaning search is unavailable, it answers by words and says why.
- `jsr index … --route cheap --tessdata <folder> --language <lang>` recognises pages with
  Tesseract; `heavy`, with the PP-OCRv6 reader. Without any recognition option, PDF
  pages with no native word are read by the `tesseract` on PATH, in `eng` and the locale's
  language where installed (the default reading); `--route heavy` turns this default off.
- `jsr list`, `dump`, `check`: listing, stored words and codes, and integrity. Code search
  checks the walked codes and selected records. `check` recomputes all stored codes.
- `jsr forget`: removes content no place names and rewrites the table to clear retired code
  values. It exits 4 while a reader pins superseded files, including table files alone.
- `jsr drop`: removes one folder's places while retaining its content.
- `jsr read [--through-helper]`, `tokens`, `helper`: reader checks and the helper role.

To keep a folder ready for an agent, give the source folder and a separate index directory once:

```sh
jsr index /documents /indexes/documents
jsr search /indexes/documents 'annual report' --json
jsr text --around 42 /indexes/documents reports/annual.pdf
jsr update /indexes/documents
```

If the useful files are all in one subfolder, add
`--in /documents/reports` to the search. That narrows **this search**, not what the
index contains. When creating a **new** index, pass just the subfolders you want
to `jsr index` instead of their parent.

To skip directories by name across a personal library, use its saved folder choices
instead. For example, after `jsr folders add /documents`, run
`jsr folders leave-out /documents 'vendor/'`, then `jsr run` and
`jsr search mine 'annual report'`. Those choices do not affect a separate index
such as `/indexes/documents`, even after `jsr update`.

`jsr --help`, `jsr -h`, `jsr help [command]` and `--help` or `-h` after a command show help. Search results give line numbers and excerpts from the stored text. Read a hit
with `jsr text <index> <folder> <path>`, or omit the folder when the index records exactly
one. Use `--around LINE` for up to 20 lines on either side or `--lines START:END` for an
inclusive range. Slices write up to 64 KiB of raw text to stdout and report original line
numbers on stderr after JSON place metadata.
For sliced or plain single-folder lookups, put `--` before dash-prefixed positional names.
Where a hit or row has `folder_hex` or `path_hex`, pass those bytes (decoded from hexadecimal) instead of
`folder` or `path`: the display strings replace bytes that are not text, so two different
names can display the same and the display string can name the other one. For all files,
`jsr text /indexes/documents` streams one JSON object per file, with its reading outcome.
Run `update` after changes or an interrupted run. If an edit may preserve both size and
modification time, `update --fingerprint-all` checks the contents of the recorded files.
The [command reference](../crates/jsr/README.md) covers offline roots, optional model flags
and resuming a first run before its first checkpoint.

`jsr` reads local files and builds and searches its indexes offline. The model runners
switch off the ONNX Runtime library's own usage reporting before loading it at every start,
including when a runner is started directly.

Explicit-path indexes use engine form 6. Personal indexes made by `jsr run` use form 7,
which records when files were last fingerprinted. An index of another form is refused
unchanged. Index the folders again into a new one.

Left out so far: a network server, live watching and macOS. On Windows the tests run
in a local Windows 11 machine (`tools/windows.sh`, see [Checks](building-and-checks.md#checks)); the tests
left out there and why are in [tools/windows/left-out.tsv](../tools/windows/left-out.tsv).

## Your index

Choose folders with `jsr folders add <folder>` and run `jsr run` to refresh your index.
Each run can work for up to 15 minutes before it saves progress and exits. Start it again
to continue. Use `jsr run --light` to refresh text and filenames without starting OCR or
embedding programs. `jsr schedule on` makes the system's scheduler start runs every five
minutes (Linux: your own service manager; Windows: the Task Scheduler; `jsr schedule off`
removes it again).
`jsr folders` shows the choices and which folders the run will walk. `jsr settings`
shows the defaults and your choices. Use `mine` in `jsr search mine <query>`,
`jsr list mine`, `jsr text mine <folder> <path>` and `jsr check mine`.
When a program update changes the index format, the next run starts a new index from your
files. The old one is removed once the new one has been in use for a week and has everything it had.
Nothing is copied, so reading scans again can take an hour or
more, and files on a disconnected drive are missing until it is back. Search uses the new
index as it fills, and `jsr state` says why it was made again. If `jsr check mine` finds
damage, start over the same way with `jsr rebuild`.

JustSearch keeps the text it read. When a file is deleted or changed, its earlier text is
[forgotten about a week later](using.md#where-things-are), or at once with `jsr forget mine`.
See [the CLI README](../crates/jsr/README.md) for all settings commands and the saved forms.

## Search from an assistant

Have JustSearch index your folders first. It need not stay open. **Connecting sends no files by itself.** When the assistant searches or reads a citation, the indexed passages, file paths and contents of a Space it receives can reach its provider. The assistant can search, read, gather everything that names a client, person or project, and show it to you as a Space in the JustSearch window. It gets no permission to edit files, the index or your settings. To a Space you made or changed it can only add files. Connecting does not change the assistant's other tools or approval settings.

    jsr assistants list
    jsr assistants connect claude --share-paths-and-passages
    jsr assistants disconnect claude

The Space it makes has one card for each file or mail, in the order of the days they are about, under a heading for each period. An open window offers it with "Show" and never switches by itself. Later the assistant can add to it, correct it or take something out, also in another conversation. Once you change that Space yourself, it is yours and a later one stands beside it.

Use `codex`, `copilot` or, on Linux, `claude-desktop` for the other programs. Both connecting and disconnecting take one command. Open a new assistant session after connecting. Claude Desktop reads its settings when it starts: quit it and open it again. Disconnecting stops the **next request even from an already-open managed session**; it cannot recall earlier results or cancel a request already being answered. A manual registration added with the provider's own command requires closing older sessions yourself. If an installed invocation explicitly selected `--installed`, its registered server also selects that exact profile.

Removing JustSearch with its uninstaller, or deleting its data, disconnects the assistants too. Before removing the Ubuntu package, run `jsr data delete` or disconnect them yourself: apt changes nobody's home.

This edits only the `justsearch` row in the assistant's user configuration. It does not change project overrides, send credentials, enable permanent tool approvals, or start a model. A damaged, linked or differently owned entry is not overwritten. If another editor changes the file, its change wins; if two different external versions cannot be combined safely, the message names the private recovery directory and both are kept. Once a managed session has been disconnected neither an edited provider file nor a later connection reauthorises its original registration. Existing files are read in-place only for configuration changes/status; an open managed server checks a tiny JustSearch-owned grant, not the assistant's account file. The date of that grant is set when the assistant asks for something; the settings say it as "Used today". What was asked is not kept.

Claude Desktop (20.3155.1 on Linux, its beta) starts a program from `~/.config/Claude/claude_desktop_config.json` and keeps the entry when it saves its own settings. It passes on the home folder and little else, so an entry also names your folders for settings and data if you moved them (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`). On Windows JustSearch does not offer it yet. A conversation on claude.ai did not see a connection of Claude Desktop on the same computer when we tried it on 25 December 2026.

Linux: real Claude Code and Codex CLI recognised and removed the registrations on two isolated user profiles; both registered servers returned an invented citation and passage with no window. The [GitHub Copilot CLI user format](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers) was tried on 25 December 2026 on Linux with Copilot CLI 1.0.129 and GitHub's Copilot app 1.8.0, both signed in to a Copilot Free account: each answered a question from an invented file, named the file and made a Space with it. After disconnecting, the app's open chat no longer had JustSearch. The app did not ask before it used JustSearch. JustSearch finds the app by the `data.db` it keeps beside those settings. Linux and Windows compile; it has not yet been tested running on Windows. Other clients can register the plain `jsr mcp` stdio command manually; see [tool inputs and replies](../crates/jsr/README.md#assistant-access). See also the [Claude Code](https://code.claude.com/docs/en/mcp) and [Codex](https://developers.openai.com/codex/mcp/) configuration references.

## Open the window with the keyboard

Turn on **Open from anywhere** in the settings, under **Keys and help**, where available, or see `jsr --installed shortcut status`. On KDE Plasma, `jsr --installed shortcut enable` assigns **Ctrl+Alt+J** to the native window if the key is free. On Windows the same command creates a dedicated per-user **JustSearch Keyboard** Start Menu link; Explorer handles the key. Windows records the key on the link but another program can still own the chord: choose a different key in the link’s Properties if needed. `shortcut disable` removes only the dedicated JustSearch shortcut, not your original app-menu entry or another app’s key. On GNOME and Xfce, use your desktop's own Keyboard settings to choose a free binding for `gtk-launch justsearch-desktop`; **Set up** there shows the steps and opens that panel when available. On Hyprland it shows the line for the settings file that is there. On other desktops, use the same command in their own settings, or open JustSearch from the application menu.

The key opens JustSearch with its installed profile; no JustSearch process needs to keep listening after you close the window. An actual Ctrl+Alt+J opened the native window on private KDE 5 and KDE 6 X11 desktops. Existing competing shortcuts were not reassigned. It compiles on Windows, but an actual keypress in Explorer and Wayland have not been tested yet.

## Parts

Each part in `crates/` has a README (what goes in, what comes out, its limits, its errors) and
its own tests; `cargo test --offline -p <part>` passes alone.

| Part | What it is |
|---|---|
| pdf | PDF reader |
| office | Word, spreadsheet and presentation readers |
| render | bounded PDF page drawing to grey pixels for recognition and colour pixels to look at, inside a helper |
| pictures | bounded JPEG, PNG, TIFF, WebP and PGM/PPM decoding to upright pixels, grey for recognition and in colour to look at, inside a helper; the outer form of HEIC photos |
| places | the town nearest to a position and its names, from public data compiled in |
| extract | file type to reader, plain-text decoding, time per file, the one panic boundary |
| tokenize | words |
| embed | tokenization and normalised mean pooling for the text model; the steps around the picture and the speech model |
| look | the picture model: its files, its program and how alike two directions are |
| listen | recordings: their sound minute by minute, the speech model and which of its words are believed |
| record | lasting record form, pure byte reader and writer |
| confine | Windows process boundary for built-in document readers; on Linux the window gives freed memory back |
| sys | per-user places, platform-specific file operations and native path bytes |
| settings | saved folder choices, exclusions and work settings |
| store | immutable table runs, records, pieces and atomic commits |
| walk | ordered folder events without following links |
| wordindex | pure positional word pieces, merging and BM25 |
| recognize | grey page to ordered lines, independent of the network executor |
| scans | recognition of scanned pages: which pages need it, attempts, both page readers and the composed text |
| runner-transport | framed child process exchange and bounded close for recognition and meaning |
| meaning | passage vectors, searched codes and exact scoring behind a ledger |
| engine | listing, fingerprinting, bounded helpers, committed word and meaning search, and the stages' store ledgers |
| api | combined search, limits, ordering and portions over a pinned index |
| jsr | settings-driven runs, command-line indexing, search, and index inspection |

[jsr-ocr](../programs/jsr-ocr/README.md) runs PP-OCRv6 small and [jsr-embed](../programs/jsr-embed/README.md)
runs the model for searching by meaning (`bekko-embedding-v1-a8m`), as `jsr-embed look` the picture model and as `jsr-embed listen` the speech model. Both are standalone programs with a [shared model runtime](../programs/model-runtime/README.md).
They use caller-supplied model paths and hashes and a caller-selected ONNX Runtime library.
Official ONNX Runtime builds include usage reporting. Both runners set
`ORT_DISABLE_TELEMETRY=1` before loading the library, whatever value they inherited and however
they were started. On Linux, usage reporting from an earlier run can have left files under
`~/.cache/Microsoft/DeveloperTools/.onnxruntime/`. The runners leave those files alone.
See the [ONNX Runtime privacy documentation](https://github.com/microsoft/onnxruntime/blob/v1.31.1/docs/Privacy.md).
The runtime runs on the CPU. Its memory arena is disabled for recognition and on for embedding. The `recognize` and `embed` parts
hold the steps around the networks. The two stage owners use
[runner-transport](../crates/runner-transport/README.md) for exchange and cleanup.
