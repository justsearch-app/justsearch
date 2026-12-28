# jsr-scans

The catalogue selects text, drawn, recognized and composed record kinds from their keys
before loading bytes. Kept vector records are outside recognition's catalogue. The engine
closes the recognition runner before it starts the meaning stage.

The recognition stage and what it uses: page decisions, attempts, portions and composition
(`decide`, `stage`), over a ledger the index lends (`ledger`); the recognition runner's owner
(`runner`), the bounded page-drawing route (`drawing`) and the supplied model's identity
(`scan_model`), and the cheap first reading (`cheap`). Depends on `record`, and on `sys`
for the cheap reader's containment only, so its
tests need no disk and a change to the store does not run them. The engine fills this part's `Bounds` and `Options` from its own and maps
its `Error` one to one to the store's kinds (damage, usage, an operation error such as the
owner's own allocation failure, and a system error as the store names it); a ledger's own
error passes through `StageError` unchanged, so exit codes are the engine's.

## The stage and its ledger

`recognize` takes one place (`Place`: kind, reader record key, served record key, outcome,
coverage) of a run (`Session`: its runner, started on first need, what was tried this run and
counted since the last portion commit, the page decisions in this portion). It reaches the
index only through `Ledger`: reading one content's kept and staged records (`Records`, also
lent by a read-only index for `check` and search's `recognized_by`: `check`, `served_model`),
and writing: keep a record, read an attempt
row, count a death or a time-out, set the place's coverage, serve a composition, make the
place wait for its reader, open the place's file checked (only when a page needs pixels and
after the runner is ready), ask whether the commit's byte budget is reached, and commit. It
never sees the index's writer, rows, summary or word batch.

The decisions (`decide`) are functions without I/O of the catalogue, the page list, the
request and the attempt counts: the request's model, the choice of a page's drawing (R1), the
sources a composition made now has and the composition that serves (R2), the plan per page (decided, to draw,
stopped at three time-outs, tried this run), settling one outcome of a drawing or a
recognition (a record kept, or a count, and `died` at the second death), the coverage and the
composed record's bytes. The loop (`stage`) draws a planned page, hands its pixels to the
runner, settles each final outcome, commits a portion after 16 page decisions, after 30 seconds
(`SAVE_AFTER`: on a slow computer sixteen pages take a quarter of an hour) or at the byte budget, and at the end composes and serves. An answer is final only once the next exchange
or the closing confirms it (`Answers`, above the runner's owner, whose interface does not
change): it is drained before each portion commit, before reuse for the same pixels, and at
the end of a file. The drawing route and the runner sit behind `Drawer`/`Pages` and
`Recognizer`; `Helper` and `Session::runner` are the real ones.

`cargo test --offline -p jsr-scans` runs the whole stage against an in-memory ledger, a
scripted drawer and a scripted runner (`src/tests.rs`): no store, no helper or model process,
no model file. `tests/CASES.md` names the brief's cases with their tests and planted faults;
`tests/COVERAGE.md` names the cases these tests hold and what they leave out. Only the runner
owner's and the drawing route's own tests start processes (Python by its path,
`/usr/bin/python3`, and the test binary itself).

## The kind `composed`, form 1 (rebuildable)

A finished scanned file's text is a record of kind `composed`. It is not part of the lasting
form (crates/record/README.md): like the engine's rows and the word pieces it is made again
from what it names, without the file, a helper or a model, and its form may change with any
version. The outer rules of a record still hold for it, so any program reads its length and
key, keeps or removes it. `jsr_record` reads and writes it (`Record::composition`,
`Composed::encode`); every reader of stored text takes it through `known` and `text`.

- `given`: 32 bytes, the SHA-256 of the `sources` part.
- `maker`: `<reader maker> + <drawing maker> + <recognized maker> + compose 3` (or `compose attachments-3` for container headings). The last stage
  is the version of the composing rule (`jsr_record::COMPOSE`): a change to how pages are set
  into the text gives other bytes, so it gets another version.
- `bounds`: exactly `chars=<n>`. File and memory bounds and the pixel ceiling act through the
  reader line and the page lines, not here.
- parts: as a `text` record of form 1 (`outcome`, `text`, `marks`, `field-*`, `notes`,
  `to-recognize`), and `sources`, required, every line ended by LF: first `reader <64 lowercase
  hex>`, the SHA-256 of the reader record's key; then one line per page of `to-recognize` in
  its order: `<page> pixels <64 hex>` (the page's drawn pixels, recognised by the maker's
  model), `<page> over pixels`, `<page> died` or `<page> failed <reason>` (what the page's
  drawing gave). A page line names what was drawn, not which `drawn` record: two drawings of
  the same pixels under other bounds give the same text.
- `outcome`: `full`, `no-text` or `cut <bound>`: `cut chars` if the composition exceeded
  `chars` (or a reader's cut left a page mark out); else the reader's cut at a program bound;
  else `cut pixels` when a page was over pixels; else `cut memory-bytes` when a page's drawing
  died; else the reader's cut at its own bound. `notes` are remarks for people; no program
  reads meaning from them.

What its key names is all its content follows from: the reader's text from the reader line (a
record never changes under its key), each page from its pixels and the model in the maker (one
`recognized` record per content, pixels and maker, the first stands), the cut from `chars`.
Since version `2-lf` a newline stands before a recognized page when the preceding text
ends and the page begins with non-whitespace. The page mark points past
that separator. A nonempty recognition already ends with a newline.
Version `3` (`attachments-3`) sets a page's recognized lines as a person reads them
(`reading.rs`), from the corners kept with each line and in whole numbers, so every computer
makes the same text:
- the program's own reader gives lines row by row. Where a gap parts running text into columns
  they are read one after the other, headings across both in their place. Running text means
  lines of about one length, close under each other, whose sentences go on from line to line (small
  letters at their beginning, broken words; in scripts without small letters full lines). Where
  the lines of both sides stand at one height, most must also fill their column. So lists, forms,
  tables, addresses side by side and anything unclear keep their rows. Tesseract finds columns
  itself and its order stays;
- a word broken by a hyphen at a line's end is whole on that line when the next line stands
  under it, or at the head of the next column, and begins with a small letter. "Reit-" before
  "und" and the like stays. A compound that has its hyphen in any case loses it there, as in the
  text of a PDF.

`page_mark::read_lines` gives the window the same order and joins. The recognitions themselves
stay as the reader wrote them. Limits: strongly bent pages, columns of short
or ragged lines and long lists in columns stay row by row, and columns written from
right to left or down the page are not known.
The character limit applies after joining. Versions `1` and `2-lf` remain readable
and `jsr check` reproduces their original texts. A normal update or full
personal run can use the existing page decisions to build the new version,
including when automatic recognition selected only the bare pages of a PDF.

A composition of an unsupported form or version is not served, counted by `jsr check`
(`compositions-not-judged`) and not judged, and made again by the next run that can.
An earlier program's text of two readers is served and counted there too, and so is a later
text that kept a page's words from one: neither can be composed again.

**R1, the choice of a page's drawing.** Among the `drawn` records of the content, page, drawing
maker and serving under the current drawing bounds (crates/record/README.md): `full` with a
serving recognition for the requested model first, then other `full`, then `failed`, then
`over pixels` and `died`; within either `full` tier the highest dpi (no note counts as 300),
then ascending key. Recognition, coverage, completion and composition use this one rule.

**R2, which composition serves.** A composition serves a request while its maker is the
request's (reader, drawing, model, this composing version), its `chars` serves (one not cut at
`chars` under any `chars`, a cut one while `chars` is not raised) and its `sources` equal the
place's reader record and the current choice (R1) of every page. Among several that do, the
one the place serves now stays. Otherwise a run composes again from the kept page results,
without drawing or recognising, once every page has a decision (and each `full` one its
recognition). While no new composition can be completed (no models and a drawing that stopped
serving, three time-outs, no runner), the place's last complete composition keeps serving
although its sources no longer hold, with coverage naming the waiting pages (a stated limit:
the reader's text alone would lose every recognised word until a model runs again).
A served text of an earlier composing version with one reader is made again from its own sources before any of this, in every run that
reaches the file, with its coverage unchanged and a commit of its own.

**The model.** The supplied one. Without route options or models (`decide::request`), in
order: the model of the composition the place serves; the place's **winner row** (below); the
one model whose complete composition holds for the content now; else the heavy maker with the
most recognised pages for the place, ties to the smallest maker as bytes. An absent option
is never read as a request for the heavy route.

**The reading and the work due are separate.** A composition's sources depend on the kept
records alone (`decide::sources`), whatever this run can do. So a run, a move, a copy and
`check` make the same composition. What is still due is the attempts' business
(`decide::plan`).

**The pending request** (`jsr_scans::preferred_key`): a stage row per content holding the
request an explicit run last asked for (`preferred 1`, then the model, the attempts' reset,
an empty line where earlier programs named the heavy runner, and the cause it waited for, one
per line), written when it changes. It is the content's, not the serving record's: a run without options counts the
place against it (its waiting and failed pages, with the counted causes and the stored one)
and starts nothing, whatever composition serves; a new explicit request replaces it. Carry-
over copies a content's stage rows (`content_rows`: winner, pending request, attempt counts)
with its records.

**Winner rows** (`jsr_scans::winner_key`): an opaque stage-owned row per content holding the
model of the composition that last served it, written when that changes. It is how a copy
or a move keeps the cheap composition it was served, with its
decisions and geometry, under an update without reader flags.

**`check`** (`jsr_scans::check`) composes each composition again from what its `sources` name,
under the record's own bounds, and compares the bytes; a reader or `recognized` record that is
gone makes that impossible and is damage. It also requires, for every page line, a `drawn`
record of the page and drawing maker with that outcome (an `over pixels`, `died` or `failed`
line names no record that composing reads).

## Container pages

Mail and ZIP use the ordinary page decisions and coverage. The drawing maker
includes the digest of the ordered attachment list. Fitted PDF pages carry
the same resolution notes as standalone pages. The drawing pipe carries the
32-byte list digest after confirmation for these kinds only. A page is drawn
only after the helper reproduces the same list. Speculative recognition skips
containers so it cannot race recognition of a forwarded copy.

A confirmed list mismatch returns a failure without pixels. A stage row for
the fingerprint and reader requests one fresh reading on the next update.
The engine keeps the original text and distinguishes the replacement with
the reader bound `<kind>-scan-retries=1`. A second mismatch fails the listed
pages together and leaves the earlier text in service. If the replacement
reader dies or loses the native prefix, the engine keeps a failure under
the replacement key and falls back to the original reading. This decision
also covers simultaneous copies and moves. A new path can reuse a previous
composition of the same content, kind and winning model when it preserves
the native prefix. In both failure cases the place reports
`failed attachment rereading`.

Other failed drawings mark the container composition incomplete
(`cut <kind>-inner` unless another cut takes precedence). Earlier
`attachments-1` and `attachments-2` compositions still replay exactly for verification. Updates
can rebuild them from saved page decisions without redrawing.

For a confirmed reading or empty answer, a stage row keyed by the shaped
pixel hash and exact model points to a recognized record. A different container
can use that hint after drawing and validating both pixels and model. It keeps
its own record with its own fingerprint. A missing hint or record costs another
reading. Forgetting can remove these hints and no composition depends on one.
Failures and attempts stay local to the original.

Composition appends recognized lines under a heading with the attachment
label and physical page. Native text keeps its priority under the character
limit, and all its byte offsets remain valid. Search and preview use the
saved text of the mail or ZIP. The attachment name is never a path to open.

## Personal reading

`jsr run` selects one reader once, without an option: Tesseract where the system has it,
else the checked PP-OCRv6 reader, else none. On Windows there is no system reader. The
command keeps a previous complete file searchable until the changed route finishes.

Changing the route gives both readers new versions in the existing maker grammar:
`-r` then the SHA-256 of the model name that was serving, and for an
interrupted switch `-p` then the hash of the unfinished requested maker.
Returning to an earlier route therefore does not revive its cached answer.
When the new route exhausts retries, the new record remains a failure.
Composition and integrity checking use the same predecessor link, within this
content and only for the same page and same pixels, to retain the earlier text.
While such an earlier text serves, a terminal time-out is a decision, so other pages of the
file can publish.

### A page's time

In a personal run a page's limit says what a page may cost, not how fast the computer is:

- **Work, not the clock.** The limit is processor time of the reader's process (`Patience` in
  `crates/runner-transport`), looked at once the same time has passed by the clock. A reader that
  used none of the processor for that long is given up, and so is one after 15 minutes by the
  clock. Drawing, and Tesseract with half as much time, are limited by the clock.
- **More after each time-out.** 60 s, then 240 s, then 900 s (`page_work`), then the page is given
  up, so no page is begun for ever. After two time-outs in a row in one run the following pages get
  more at once: the computer is slow, not the page. After a stopped stage as well: a time-out says
  nothing of whether the reader works.
- **A run keeps its end.** A person's stop ends a page within two seconds. The end of the stage's
  share ends one that had the usual time, except the first page of the stage: that one goes on to
  the end of the run (`Session::turn`). None of this is a try, except for that first page. It had all
  the time there was, and would otherwise begin anew in every run.
- **The rest is found at once.** The text is made without a page that ran out of time. Its line in
  `sources` is `failed not read in time`, which names no record. Once the page is read, the sources
  differ and the text gets another key, so records stay immutable. A file whose earlier complete
  text serves (the editions above) keeps that text instead.
- **Last in line.** Places whose waiting pages all ran out of time come after all others, and such
  a page inside another file waits until its place does.

Programs up to 0.9.0 kept a page as `died` after three minutes by the clock, on a slow or busy
computer without any fault of the page, and counted it as `recognition died`. This program words a
real death differently (`recognition runner died twice`), so such a place is looked at once more. If
its counts name three time-outs, the file gets an edition of the same reading: what was read is
taken over under the new maker (`take_over`) and only the pages given up are read again. The same
goes for a page they could not draw in that time, and for a reading that followed another reader or
other languages.

They take a text with a page `not read in time` for damaged when they check an index, because it names
a page without a record of its outcome. That matters only to someone who goes back to them.

**What is damage.** Only what is read from the index. A reader that will not end, a computer
without memory, or a page drawn differently than before is trouble with that program or page. A
reader that may still be there after 30 s makes the reader unavailable for the rest of the run, and
its last page waits as before. A page that comes out different each time it is drawn is given up
after three tries.

In a personal run the heavy reader closes after at most four answers, earlier
at a commit or end of file. A page reaching half the pixel ceiling is isolated
on both sides. Closing still confirms the last answer; a protocol violation
cannot get through by arriving during recycling.

## Routes

A run's route (`Options::route`, `jsr index --route`) names the one reader of its pages:

- `heavy` (the default, as before): the PP-OCRv6 runner for every page; compositions of
  form 1, unchanged.
- `cheap`: the cheap reader alone (Tesseract, below) for every page; never starts the heavy
  runner.

The reader's maker, the composition's maker stage, is the route's identity. Every reading is
kept under its own maker and pixels (`recognized` form 1 for the heavy reader, form 2 for the
cheap one), so returning to a route reuses what it read. Attempts are counted per maker.
Without a cheap reader (no program, no language data, a platform without containment) the
cheap route asks for nothing and its pages wait, the last complete composition serving. A run
without route options keeps serving what the place serves and, when no composition serves,
composes only from heavy readings, apart from the default reading (below).

**The kind `composed`, form 2**: as form 1, with the cheap reader's maker as the model and
each `pixels` line of `sources` ending in ` first`; older programs treat the form as unknown.

**Earlier programs** had a third route, `adaptive <version> | <cheap maker> | <heavy maker>`:
the heavy reader read a page again when the cheap reading fell short. Its compositions (form 2,
with ` heavy` and ` fallback` beside ` first`) are read and served as text, and `check` takes
them as they are, without composing them again. A run without a reader leaves them; a run with
one reads the file again, whole. A page that then fails for good has no text (the earlier one
is not retained). A moved or copied file whose content such a text served waits for its
reader like a new one.

## Photographed pages

Tesseract reads clean scans well and pages held before a camera badly. `second_look` reads one
picture file again with the own reader, after Tesseract settled it. On 48 photographed pages
the page searched for was among the first ten results for 30 with Tesseract, for 44 with this rule
(26 December 2026).

- `camera` tells a photo from a scan by its edges: a scan's are evenly white. It named all 48
  photographs and 3 of 12 clean pages; those are read once more for nothing.
- What the own reader finds is served only if it holds a letter or a digit and the page is not found by
  fewer words than before: of the words in lines Tesseract read surely (0.8 and more), as many or more
  may not be missing as the page gains (`loses`). Two of them run together count as missing. Else, and
  when it or the drawing fails or takes too long, the place stays as it was.
- The text's maker is the own reader's with `-photo` and a hash of the languages chosen for Tesseract behind its
  `recognize` step. The route `cheap` serves it as its own while the languages are the same; with
  other ones Tesseract reads the picture first, as every scan.
- One attempt row per content, version of the rule and version of the reader says `plain` (no photo),
  `kept` (nothing better found) or how often it failed. Tesseract's own run writes `plain` when
  `Options.second` is set, so that no scan is drawn twice. Earlier programs ignore these rows, and read
  such a photo with Tesseract again.
- `scan_model::writes` lists the languages the own reader can write. Pages inside PDFs and archives
  are not looked at again.

## The default reading

A personal full run (`Options::default` with its reader chosen, so explicit) reads every listed
page: those without native words and those with one to nine. The rest of this section is about
runs of a named index given no recognition option.

`Options::default` (a run given no recognition option): in a PDF place serving no composition
of its content and with no explicit request on record (`preferred`), the pages listed for
recognition whose native text holds no index word (the `bare` pages of the reader's evidence) are read
by the cheap reader alone, as the cheap route reads them; the place's other listed pages are
not drawn and wait with `models/runtime not supplied`, counted under the same request as a
later run without options counts them. Its reader, `cheap::default_reader`, is asked for
once per run at the first such page: `tesseract` on PATH answering `--list-langs` and
an identity probe through containment (both streams read), the folder `--list-langs`
names, the locale's language if listed and then `eng` if listed (a fixed table from the
two-letter code; `zh_CN` and `zh_SG` `chi_sim`, `zh_TW`, `zh_HK` and `zh_MO` `chi_tra`; C and
POSIX none). Without it the place is as without the default. It is not explicit: it writes no
`preferred` row, and a served composition (cheap, heavy or the default's) keeps serving. A
run given no recognition option that finds no composition over the whole list takes one over
the default's pages alone (a move, a copy, another locale), reading nothing and
asking for no reader; a run given any recognition option reuses whole lists only, as before
the default. The probe reads the version and the listing on either stream (the header on one,
the names on the other). Its program is the one `--route cheap` uses: `resolve("tesseract")`,
the first file named `tesseract` on PATH (an empty entry is the working folder), nothing past
it. Both calls must exit 0, which `--route cheap` does not ask of the identity probe. One deadline
bounds the two calls together; reading and hashing the language data afterwards is the same
one-off step `--route cheap` takes and is not bounded by it. Past that deadline, or when the
program is not runnable, a call exits other than 0, or it names no version or no data folder,
there is no default and the pages wait. This limit is shared with the explicit route: where that resolver and a shell
choose differently (a file earlier on PATH that is not executable or does not answer, an
empty entry's file in the working folder), the default does not run, as `--route cheap`
would fail. The probe waits for nothing past its deadline, also not for pipes a child of the
program keeps open.

## Cheap first reading

`cheap::Tesseract` runs the supplied program once per page: on Linux through `jsr_sys::contained`
(`prlimit`: address space 4 GiB, processor time the page deadline plus one second, no core
files; an empty environment but `OMP_THREAD_LIMIT=1`), the page as an 8-bit grey PGM on
standard input and Tesseract's word table on standard output (`stdin stdout --tessdata-dir
<dir> -l <lang> --oem 1 --psm 3 [--dpi <d>] -c tessedit_create_tsv=1 -c
tessedit_create_txt=0`), no shell, no file name. The wall deadline is the stage's page
deadline; output past 32 MiB and error output past 64 KiB are not kept (the reading dies);
the child is killed and reaped at the deadline (a time-out). On Linux the drawing
helper requests SIGKILL if its parent thread dies. For Tesseract pages the program
tries the same through util-linux setpriv, checking support once within the first
page deadline. Without that support ordinary deadlines still apply, but a stopped
Tesseract can outlive a hard kill of its parent. Neither signal covers the interval
before the child arms it or additional descendants.

Its maker is found once per run
from its hOCR header and each language's `<lang>.traineddata` in the given folder. Asking for
the feature report (`--version`) can trigger a hostname lookup in a linked library. Instead,
send one fixed white pixel on standard input (`- stdout`, the given data folder, the first
selected language, engine 1, segmentation 6, hOCR on, plain text off). Read only the
`ocr-system` metadata line for the version. Never substitute a page, a filename, an inferred
version or a feature report. This loads one language even for an idle identity check; a
missing answer leaves the identity unknown.

Words are the
table's level-5 rows with text and a confidence of at least 0; lines join their words with one
space, their corners are the union of the words' boxes, their confidence the
character-weighted mean word confidence. PDF pages pass their drawing dpi; pictures pass none.

**The turn** (steps version 3). A page photographed sideways or upside down (a phone
held across, a letter lying the other way on the table) comes out of the first look as many
unsure words. When the first look read at least three words, fewer than 20 sure ones and fewer
than a quarter of them sure, the page is read turned by one, two and three quarters, within
what is left of the page's time; the turn with the most sure words replaces the first look when
it has at least two and at least twice as many as the first look had, and the further looks
below then read the turned page. Photographs without text (almost no words) and pages read
upright (mostly sure words) are read once as before. On 40 public phone photographs of letters
and receipts (SmartDoc-QA) the sender or the sum became findable on 19 instead of 1; about one
camera photo in twenty without a page tries the three turns in vain. Raising the steps to 3 reads every
picture and scanned page of an index once more, read before with steps 2.

**The second look** (steps version 2). Tesseract's page layout (`--psm 3`) drops text it takes
for a picture: on phone photos a quarter of the printed numbers (table columns, a count beside
its label), and the quantities on cards like the challenger's inventory tickets. When the first
look read at least three sure words (three letters or digits, confidence 80 or more) and
text-like ink lies outside its words, the page is read once more as sparse text (`--psm 11`)
within what is left of the page's time. Text-like ink: Otsu's threshold, the first look's word
boxes grown by a third of the median sure word height h removed, then squares of 2h with 4 to
45 % ink in at least 30 % of their rows and 20 % of their columns, and ink inside the middle half
of its bounds (a box to tick or a frame alone is no text). Of the second look only words
are kept that reach confidence 80, hold a letter or digit, stand between 0.5 h and 2.5 h tall and
lie at most a third over a word of the first look; they form their own lines after the first
look's, so its text and order stay as they were. A second look that fails or runs out of time
leaves the first reading. Photographs without text (fewer than three sure words) and scans read
whole get no second look.

**The look again** (also steps version 2). On a PDF page whose first look read fewer than three
sure words, Tesseract's one threshold for the whole page often took grey paper in a white border
for ink, or a slide's or cover's title for part of a picture: the page came out empty. Such a
page is read once more as sparse text with a local threshold (`--psm 11 -c
thresholding_method=2`) within what is left of the page's time, and only its sure words that lie
at most a third over a word of the first look are added, in their own lines after it. Pictures
(they pass no dpi) never get it: on photographs without text it would more than double their reading time
and find nothing. A look again that fails or runs out of time leaves the first reading.
Elsewhere than Linux, or without `prlimit`, the reader is unavailable with that reason: no
other present dependency can limit a foreign program's memory without unsafe code.

No commit falls between a file's last page decision and its text. Earlier versions could commit
there, and a kill right after it left recognized pages that the served text lacks, with nothing
due. The engine visits such a file again (`unserved_pages`) and composes its text from the kept
records, in the next run that has any scan to read. It alone starts no look at the scans.

## Photos that look like writing

`signs` counts, on a drawn picture shrunk to 1280 points, the small dark marks of like height that
stand in lines, across or down. It reads nothing and decides only an order: the engine
(`PhotoOrder`) reads a camera's newest 12 photos first, then looks at the others, 64 at a time, and
reads at once those that count 200 or more. The rest follows by its count, after every eight the
newest of those left. Every photo is read in the end, with the same result. On 221 public photographs of pages in
14 languages nine of ten count 50 or more, on 191 photos without a page one in five. A look costs
about a tenth of a second of a slow computer where reading a large photo costs four. The count is
kept by content (`signs_key`), so no photo is looked at twice, and a
commit before the first look and every ten seconds keeps what a run that is cut off then has done. iPhone photos (HEIC), whose decoding
takes as long as the reading, and runs with helpers that read ahead keep the order of time.

## Reading ahead

A caller can let a session read ahead (`Session::look_ahead`, the engine's `scan_helpers`
option). It then names the files that come next (`read_ahead`), and helper threads draw their
pages and run the cheap reader on them. The stage still goes page by page in the same order: it
plans, draws, settles, commits and composes as without helpers. Only where it would run the
cheap reader on drawn pixels it first asks for a helper's reading of that page. It takes the
reading if the pixels (by SHA-256) and the dpi are the same, waits if a helper is at that page,
and otherwise reads the page itself.

Pages read at the same time slow each other down, so while helpers work each page gets twice its
usual time, from a helper or from the stage. Otherwise a page that just fits its time alone
could time out, and three time-outs give it up. This also holds for a page that happens to be
read alone, so a page that needs between once and twice the usual time can get its text here and
time out without helpers. A page a helper failed on gets the usual time from the stage. Once the
run must stop, the stage's last page gets no more than the usual time, whether the stage reads
it or waits for a helper that is at it, and the helpers begin no other page, neither drawing nor
reading it. If that helper fails, the page isn't read again in this run, also not when the scans
get another turn later in it. So a run that comes to a page finishes one, however short it is. A
page whose helper isn't done by then counts as not tried.

Helpers write nothing. A death, time-out or other failure of a helper is dropped, so a page's
tries are counted only for the stage's own readings. After six failures in a row the helpers
stop and pages get their usual time again. Because a stop loses them, at most three pages a
helper are under way or read and not used yet, also within one long PDF, and no further file is
opened while that limit is used up. Which pages are offered is a guess from the kept records and
the tries of this run. A wrong guess costs time only. So do pages with exactly the same pixels:
the stage reads one of them, helpers may read several (64 equal pages took 4% longer in a
trial). Each page is drawn twice, which took about a twentieth of the reading time in a trial.
The helpers draw the pages of a file one after another with one process, because each such
process holds all the file's bytes. It ends when the file's last page is drawn. Closing kills
the readings and the drawing processes under way and waits up to five seconds for the helpers.

There is no reading ahead in light runs, in a run with less than ten seconds left for the scans,
for a first try after a stopped stage, for the model runner's pages, or with a reader that has
no `Cheap::another`.

## Model identity

`scan_model` pins the SHA-256 of the five `inference.onnx` files and the three dictionaries, checks
them before a runner starts (`command`), and names the recognized maker (`maker`) and the
drawing makers (`drawing`). The features `scan-model`, `scan-setting`, `scan-pdf` and
`scan-drawing` are identity variants for checks only (release builds refuse them); the engine's
and `jsr`'s features of the same names pass them on.

## Drawing checked bytes

`drawing::Drawing` is the separate page-drawing route for recognition's caller. It does not
select pages or keep pixels/attempts/records. `open` takes an opened file and the committed
SHA-256, holds a snapshot of at most `Bounds.file_bytes`, and closes the file before launch.
The snapshot permits replacement helpers to use identical bytes even after an in-place rewrite.
The caller holds at most file-bytes plus one pixel answer and bounded framing; decoder allocations
occur only in the helper. File I/O errors are returned, over-file-bytes is a source refusal.

`start` launches the configured jsr helper command with `draw pdf|picture`, announces its PID
before sending, streams the snapshot while computing SHA-256, then confirms only a matching
fingerprint. A mismatch is `Changed`: no pages may follow. The helper independently checks the
source length before allocation and waits for confirmation before opening any decoder.
`page` asks for one one-based page. Answers are pixels (including notes), over pixels, failed,
died or time-out, inside a `Result`. Asking without a live session is an error naming that
misuse. A page reply during setup or a ready reply during a page is an error naming the wrong
state; page errors retire the session. Errors checking the helper's process status propagate.
Dimensions and exact payload length are checked against the pixel ceiling
before allocating. Failure reasons and notes are at most 4096 UTF-8 bytes (a defensive guess),
without control characters. Invalid/truncated/oversized framing counts as died.

The default pixel ceiling is 50,000,000 (scans agreement), PDFs start at render's default 300 dpi and fit down to 150 when needed,
and file/memory/time use `Bounds` (100 MiB, 512 MiB, 60 s). Each setup and each page has its own
deadline, including pipe writes and reads. The helper's allocator limit and independent watchdog
contain decoder allocation failures and hangs. On death/time-out the session kills/reaps its
child and joins its pipe worker before returning. Call `start` again before the next page to
use a replacement helper and the original snapshot. Dropping Drawing reaps any remaining helper.
No saved format or reader output changes. Windows execution is left to part 7.

The private binary pipe protocol is little-endian: u64 input length, input bytes, u8 confirmation
(1 accepts, anything else exits), then helper byte `R`. Each request is u64 page number. Responses
start with u8: 0 = u32 width, u32 height, text notes, u64 pixel length and grey bytes; 1 = over
pixels; 2 = text failure reason. Text is u16 byte length followed by UTF-8. Idle between requests
has no helper watchdog; setup and drawing do. EOF between requests closes the session.

## iPhone photos

`photo` gets the pixels of a HEIC or HEIF photo from a program of the person's system, sealed off
(sys README, "Sealed programs"): `/usr/bin/magick` (ImageMagick 7), else
`/usr/bin/heif-thumbnailer` (libheif). No decoder is shipped, loaded or fetched. `Drawing` asks
once per opened photo, after confirming the fingerprint. The answer, a PGM, PPM or PNG, then takes
the place of the source and is read in the guarded drawing helper like any picture. The photo
is made to fit the pixel ceiling, upright by its container's turn (its EXIF turn is the
camera's note of the same and is left alone); colours are not converted from the phone's wide range.
Bounds: 4 GiB of address space, the page deadline but at least 12 seconds, four times that in
processor time, `file-bytes` for the answer. A photo the program refuses is `failed`; a death or
time-out counts as any drawing's.

A program counts as working when it reads a small HEVC photo built into this part
(`photo-probe.heic`, made for it) within 5 seconds; many systems have the program and lack the
decoder. The answer holds for the process; that there is none is asked again after a minute.

Without a working program the page is settled as `failed` with `photo::NO_READER`, under the
drawing maker `pictures heif-0`, without opening the file: nothing is tried in vain, and later
runs do nothing. The engine makes such a file due again in a run that finds a program
(`readable_photo`), which then draws under `pictures heif-1`. A photo read once keeps that maker
and its text when the program goes away.

Another version of the program can give slightly other pixels. Such a page is therefore known by
its file and not by its pixels (`decide::pixel_hash`), so recognition is neither lost nor
repeated after a system update. A photo refused by an older decoder is not tried again.

## Videos

`film` gets frames of a video from the system's own programs: on Linux (`film/sealed.rs`) from
`ffprobe` and `ffmpeg`, sealed off (sys README, "Sealed programs"), on Windows (`film/parts.rs`) from
the closed-off helper that plays them ("Playing"). No decoder is shipped, loaded or fetched. `Drawing` of the kind `video` has
four pages: the frames at (2n-1)/8 of the length, and up to 104 more between them (`share`, `frames`). The video is not copied: the programs see that
one opened file read-only. It is not compared with its fingerprint either, which would take all
of its bytes; the caller answers for its size and time.

On Linux the program may open the listed containers only and no address or second file; it uses one
thread, 4 GiB of address space and the page deadline, between 10 and 30 seconds. It turns a frame upright,
gives it square pixels and at most as many as asked for, and answers with a PPM, which only the
guarded drawing helper reads. A still picture beside a sound track (a cover) is no video. A length
nobody knows counts as 8 seconds; where the wanted moment gives nothing the nearest one before it
is taken. Wide phone colours (HDR) are not converted.

On Windows a frame has at most 1280 x 720 points, and a video whose sound nothing there reads still
shows its pictures. A drive too slow for an answer is a `Timeout`, not a damaged file.

Without the programs or without the part for a video's coding the answer is `NoReader`, which may
be another one tomorrow. A damaged file, or one without a picture, is `failed` for good.

## Playing

`playing` hands out a video or a recording as it is played: parts of half a second, each with 15
finished pictures and the sound (48 kHz, two ears, 16 bit). `about` says its length and whether it has
either, `still` the one picture at a second, `Playing::start` begins at a second, `next` gives the
next part. On Linux one `ffmpeg` reads the file as above and writes bare points of colour, and another
bare samples. The program that plays makes small JPEG pictures of the points itself, on both systems
(`jsr_pictures::jpeg_of`), no larger than they are seen (`seen`). So no byte that a file wrote reaches the window, only colours and loudness.
Two parts are made ahead, then the programs stand still until one is taken; they end when `Playing`
is dropped. At most 1280 x 720 points, two threads for reading pictures, 4 GiB of address space, 20
seconds for a part.

On Windows the closed-off helper (`jsr helper media`, `jsr_sys::spawn_player`) reads the file with the
system's own media parts, so nothing is downloaded and what plays is what Windows can play: also
HEVC of an iPhone where Windows has Microsoft's part for it, as Windows 11 does. It writes bare
brightness and colours, turned and made smaller there (`playing/picture.rs`), and bare samples, always
30 pictures a second and with silence for gaps (`playing/steady.rs`). A video of which only the pictures or only the sound
can be read is refused, for half of it would pass for all.

## Model runner

`runner::Runner::new(argv, deadline, pixel_ceiling)` constructs a lazy, exclusive
owner. Its first `recognize(width, height, gray_bytes)` starts the supplied command.
Every call attempts one page and returns `Lines` (text, four corners, confidence),
`Timeout`, `Died`, or `Unavailable(reason)`. The latter names a spawn failure or
the runner's explicit startup diagnostic; malformed startup output is `Died`.
The deadline includes startup and both directions of pipe IO. Separate input and output threads
allow the owner to kill a runner stuck on either pipe. Failed exchanges abort it
and the next call can start a fresh process after it is reaped. Explicit `close`,
Drop, caller errors and unwinding use the same cleanup. The closing deadline is
one second, the recognition owner's prior drain window. It includes reaping and
joining the workers. A process still present at that deadline is reported with
its command and PID and prevents a new start. Lines are returned only
after the entire page is written and a matching answer is received. Cleanup failures
and internal state failures (including poisoned locks) are explanatory errors;
Drop reports them on stderr. Nothing is persisted by this process owner. Page decisions and attempt counts belong to
the stage above it, not to the owner.

[Runner transport](../runner-transport/README.md) owns process launch, framing,
request numbers, deadlines and cleanup. Page messages and their validation live
here. See the [OCR runner protocol](../../programs/jsr-ocr/README.md#production-protocol-and-bounds). Output is at most 153,720,013 payload bytes (plus eight frame
bytes), derived there from PP-OCRv6's 3000 boxes, 800 CTC steps and 64-byte labels.
Startup diagnostics are separately bounded to 65,536 UTF-8 bytes. Declared bounds,
length arithmetic, exact framing, UTF-8 and finite f32 values are checked before
returning any lines. Caller pages must match their dimensions and the configured
ceiling (at most 50M pixels). Invalid caller inputs return an error. An owner keeps
at most one page exchange active; the IO threads' queues cannot accumulate work
because the API requires exclusive mutable access and waits for every exchange.

`crates/engine/examples/runner_owner.rs` (built as `-p jsr-engine --example
runner_owner`, under that name) drives the owner by JSON lines, for checks with real processes. Its
serde_json dev dependency parses checker commands. This part's slow check (`slow/run.sh`) owns the
blocked-write deadline test (`slow/blocked_write.rs`, a test target cargo does not run by
default) and requires its `runner-answer-before-write` plant to fail it: blocked-pipe
deadlines depend on real scheduling. Fast tests cover protocol ordering and
deterministic framing/decoding, with production faults in tools/planted.sh.
