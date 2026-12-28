# jsr-api

The library part through which a program uses the person's index (step 6, part 6a): plain
function calls on values. Nothing in it prints, reads the command line or ends the process;
the environment is read only for the places' own variables. The `jsr` commands `search`,
`text`, `state`, `settings`, `folders` and `schedule` call it and only format its values;
`crates/jsr/examples/library.rs` calls each function directly.

`Mine::new(<programs folder>)` is given, once, the folder that holds `jsr` and the model
programs; children are started only from there, never from beside the calling program.
Personal operations check for newer settings, registry and index forms when called,
including on an existing handle.

- `Mine::open()`: the person's index, pinned at its newest commit for as long as the value is
  kept. A caller that keeps it gets further portions from the first portion's commit.
- `search(&SearchIndex, &Request, &mut SearchSession)`: hits and metadata (below).
  `Mine::session` gives a session its model program from the programs folder.
- `read(&SearchIndex, &ReadRequest)`: one file's stored text, whole or a window of lines
  (`Lines`, or `Around` a line, 20 lines on either side), at most 1,000,000 bytes, cut at a
  character's end with the line and byte to go on from; a first line can be started some
  bytes in. Folder and path are text, resolved as `jsr text` resolves them, or the exact bytes
  hits give in hexadecimal. With a hit's `version` it says whether the text served now is
  another one, and a file that left the index is the error `gone`. The file itself is never
  opened. `Reading::json` is the promised read form.
- `Mine::state()`: what `jsr state --json` shows. If an existing handle encounters
  newer data, the view contains an `other-form` error object.
- `Mine::models()` lists the model entries for this platform and their current states.
  `Mine::check_model(name)` checks files supplied by hand and runs the consumer probe.
  `Mine::fetch_model(name, agreed_digest)` accepts only the approved catalogue revision;
  `model_prerequisite(name, system_ocr)` gives the desktop a cheap missing-program hint,
  not a substitute for the real verification.
- `Mine::settings()` and `Mine::change(<change number last seen>, Edit)`: the settings, and a
  change of them as step 3 makes it.
- `Mine::schedule()`, `schedule_on(on_battery)`, `schedule_off()`: the scheduler's entries
  (systemd user timers on Linux, Task Scheduler entries on Windows).
  `observe_schedule()` queries the same state without cleaning any pending definitions or failed units.
- `Mine::look_now()`: starts one run and returns at once, through the scheduler's full entry
  when the schedule is on, otherwise as a child `jsr run`; a run seen working starts nothing.

Errors of `read` and of the promised forms are `Error`: a kind (`usage`, `no-index`,
`damaged`, `other-form`, `locked`, `no-such-folder`, `no-such-file`, `gone`, `portion`,
`failed`), one line of words and the exit status the commands give it.

The personal part also keeps the index record, the run journal and the scheduler's entries
that `jsr run` and `jsr schedule` use.

## Finding a file

Keep `let view = index.discovery()` on the worker owning the pinned index.
Call `view.search(&Request::new("8742 renewal"), &mut session)` for each
edit. With a personal index, `SearchSession::with_starting_model` lets
words and filenames answer while the optional model starts. Inspect
`page.content.fallback` and use the returned mode and snapshot for paging.
See [mixed results](../jsr/README.md#finding-a-file) for ordering and limits.

Pair `page.hits` with `page.groups` in order. A copy group carries a
`representative` and the other `copies`, each with its own native folder,
relative path, recorded status and version. Pass that member's bytes and
version to `read`. Never transfer a citation to another member. A
`similar_to` value points to an earlier one-based rank within the same
shortlist. It says nothing about identity or which revision to choose.
Use `view.locations(&request, &mut session)` from offset zero for the
ungrouped order. Keep the chosen view, limits and request fixed while paging.

Copy original folder and relative path bytes before sending results to the
window. A `DiscoveryHit::Reading` carries a version for readback. A
`DiscoveryHit::Name` borrows a listing entry and reports whether a reading
exists. Its outcome and visibility belong to the pinned listing. Drop the
view and reopen after a refresh. The first eligible question prepares the
same in-memory lookup described below. Content-only callers can keep using
`search` without that cost.

For a reading, each line in `hit.file.lines` has an absolute byte start
and a list of source spans. A source's `location` describes its page,
slide, minute of a recording, cell, ZIP member or ordinary stored text. Pass
`source.jump(&hit.version)` with that result's folder and path to
`jsr_api::jump`. Use `Name::Bytes` with the original byte vectors.
The call checks the served version before using the range. On a
refreshed index an obsolete reference returns `ErrorKind::Gone`.
To read a window and compare versions, use `read` as before.

## Filename lookup

Use `let names = index.names()?` on a pinned `SearchIndex`, then
`names.search("falcon 8742 .txt", 0, 10)?` for the first ten locations.
The arguments are clues, zero-based offset and limit (0–1000). The page borrows
its hits and exposes the total, snapshot token and folder coverage even on a miss.
A hit identifies a recorded location by the original folder and relative path bytes.
Use the same pinned index to read it if it has a record. Its observed outcome
can describe a later attempt than the stored reading.

Prepare once for the typing session. Preparation walks the recorded places and
retains native names, normalized paths, status and a two-byte hint from each valid
served fingerprint. Beyond the similarity window, grouping can skip rereading a
place when its hint occurs only once among all candidates. A repeated hint still
requires exact fingerprint comparison. With incomplete identity information,
grouping falls back to the full lookups. Cost of the listing scales with
their total length. A failed walk returns an error without a partial view. The
last question keeps all matching row numbers before filters or pagination.
Extending a fragment scans just those rows. Other edits, including changing
a suffix, can require a full scan. Ranking keeps at most offset plus limit
entries per rank, bounded by the listing. Dropping the view releases this memory.
Reopen the index and prepare again for a newer snapshot.
[Matching and output](../jsr/README.md#filename-search) apply to the CLI and the library.

## Search

`search(&SearchIndex, &Request, &mut SearchSession)` returns hits and metadata for a
question on an open, pinned index. A caller can keep the index and session for a batch.
The function returns usage, index, and continuation errors as values. It writes no files
and produces no output on stdout or stderr. Runner diagnostics are available from the
session.

Choose words, meaning, or both. On an index opened through `Mine`, each question
checks the current `bekko-a8m` entry, ignoring caller-supplied paths. A usable entry
selects both lists by default, otherwise only words. An index opened directly by path
still uses explicit model options and defaults to words without them. The personal
answer’s `waiting_for_languages` and `waiting_for_reader` come from the last
completed full run, not the pinned index. A reader wait names the entry and
number of scanned pages needing it. Neither wait starts a download. Both uses the first 100 relevance results from
each list. It subtracts each list's score floor, divides by the sum of those differences,
and adds the shares for each file. A flat list contributes equal shares. The words list
supplies citations for files it finds, and the meaning list supplies passages for files
it finds.

Path, kind and served modification time limit the eligible files before ranking.
Relevance, newest or oldest orders the resulting list before it is cut into portions.
Use the returned `at` and effective mode to request a further portion. Hits carry their
served version, file metadata, contributing lists and ranks. Answer metadata reports
how the lists ran, exact result counts and whole-index coverage.

Citation selection uses the engine's original 4,096-byte JSON budget, including the newline.
The new fields add at most 304 bytes, giving a 4,400-byte ceiling. If the original hit with an
empty citation array already exceeds 4,096 bytes, search keeps the full identity and allows
up to 512 bytes for citations before adding the new fields.

## Pictures by what they show

`NameSearch::alike` gives pictures whose look (crates/engine README, “Looks”) is like the
question's direction, within the request's filters, each content once. `LookSession` asks the
model program for that direction beside the search, remembers the last answers, and closes the
program after some quiet time. A question of numbers only, or a quoted one, asks for no picture.

Videos the picture model looked at are offered with them, each as alike as the best of its
frames, four or more by its length; `NamePage::moments` says which frame it is and its second (`frame` and `second` in the
JSON). A question with a word for pictures ("fotos von ...") gets no video, one with "video" no
picture; "film" and "clip" mean other things too and change nothing. Filters by kind hold as for
any file (`video`).

They are suggestions. A picture is offered from a likeness of 0.705, within 0.05 of the best and
0.067 above that of an ordinary picture, so that "test" or "screenshot" brings none.
A single word is put to the model as `Foto: <word>`, which finds more of the things such words name; many ("auto",
"boot") may still bring nothing.
`settings pictures off` stops both the looking and the offering; the looks made stay in the index.
`settings recordings off` stops the listening; what was heard stays the text of its file and is found.
On 522 public outdoor photos and 153 scanned pages (22 December 2026) the best picture of 62
questions about the photos reached 0.702 to 0.841; that of 20 questions about things in none of
them 0.695 at most, of 24 about papers 0.702, and of 12 odd ones 0.702. The searches of the
command line and of assistants do not offer them.
