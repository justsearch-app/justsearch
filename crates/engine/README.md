# jsr-engine

From an ordered source of places to one committed listing, lasting text and vector records,
and word pieces. Depends on store, record, scans, meaning, walk, wordindex, tokenize, sys and
extract's shared extension routing. Reader execution remains in the helper.
`Source` supplies events and opened inputs; `FolderSource` uses the real walk. A run uses
`Source::bound()`: for `FolderSource` a source that binds each folder for the whole run (below). `GeneratedSource`
is for cost figures. `Options` supplies the helper command, reader identities, bounds and walk
time. `decide` holds admission, retry, reuse, version and incomplete-subtree decisions without
I/O or a clock. `run` owns fingerprinting, helper processes, commits and upkeep. `helper` holds
the `Readers` interface (`HelperCommand` starts fresh helpers and `TwoLanes` also reuses
text helpers; tests put their own readers in `Engine.readers`), and `pieces` the word pieces, their
marks and the choice of what to merge. The runner owner, the page-drawing route and the
model identity are the `scans` part's (its README).

`Index::visit_places` yields each recorded folder reference, relative path bytes and
place in listing order, including places without a served record. It reads no file
contents. If a listing read or decode fails, discard any accumulated answer.

`Engine::run` streams the walk against paged table rows, commits waiting places in bounded
portions, then processes the listing in pages. Waiting and unopened places retain their whole
last served version; new waiting places take no part in ranking. Size and time in the listing
are always the walk's observations. SHA-256 is computed by the parent on the opened file;
size and time must match both the walk and the completed read. The fingerprint pass reads at
most the opened file's observed size plus one byte, so concurrent growth cannot extend it
without end. Fingerprint I/O failures remain unopened and are retried. Unread kinds have no fingerprint
and no document. Explicit-path indexes preserve the places of an empty root that
previously held files and mark a fresh readable empty root complete. Incomplete
subtrees keep serving their previous versions. Neither a run nor drop
removes costly content. `forget` removes every reader version only after no listed place names
its fingerprint, compacts stale word pieces, then rewrites the table. This clears retired
code values from the newest commit's files. Pinned snapshots can retain retired record,
piece or table files. A pin holding only superseded table files also causes CLI exit 4.

The personal run checks its elapsed time and the settings change number during the walk
and between items of work. It holds candidate deletions until their folder walk reaches
the end. It reads waiting versions by age, reserving time for recognition and vectors
when those stages have work. A light slice can reuse previously committed derived records
and starts only the normal reading helpers. Personal engine form 7 adds the time of each
file's last fingerprint, an ordered lookup by that time, the commit number at
which a file began waiting so the run can read older work first, and one record per chosen
folder (`j` plus its number): the path as chosen, the real path and file system it led to at
the last look, and those of the mounts below it. A missing or empty folder's files leave only
where this record shows that it is gone, not away. A recheck that only advances
that time publishes bookkeeping without reporting new searchable content. Form 6 remains
the row form for explicit-path indexes.

`WordList::locations()` exposes the recorded folder and relative path bytes
of retained candidates in rank order. Callers merging lists can choose a
page before fetching citations through `hits`. `ranked_place` reads a
candidate's pinned listing row, including its served identity.
`comparison_text` checks the retained record byte count before fetching
a text sample. File discovery uses both to compare indexed versions
without touching originals. On small indexes `other_vector_places`
can select one eligible place for each remaining fingerprint after a
crowded meaning search.

A content search restricted to a folder or path walks just that range of the pinned place table.
An exact path and its descendants are adjacent: the stored separator is zero. A similarly
named sibling is outside the range. A maximum-length key can be selected or end a page;
longer filters cannot match. As with other bounded reads, unrelated damaged data
outside the blocks searched may go unnoticed until `check` reads the whole index.
For date-ordered word matches use the filter's served times when available. Otherwise
look up one date per hit until 1 in 128 documents (rounded up, at most 32 lookups);
for more hits load times once in key order. The crossover is a guess to bound scattered
reads on broad questions without scanning every place for a few matches.

`Index` pins one store commit. Search uses wordindex's ranking and positional reads, with at
most 32 distinct query words and phrases in one field. Outside quotes, a run of two or more
Thai, Lao, Khmer or Myanmar letters and marks with no character between them in the question
(each a word, tokenize README) is a phrase, as if quoted: several runs are each required, and
a run matches inside longer words, as Han does. A single such letter is a loose word.
Questions with more than 32 distinct words choose among the first 256: in question order,
closed-quote words in quote order and the runs' phrases, each phrase whole or not at all (one
that does not fit whole in 32 distinct words, or holds a word beyond the first 256, is left
out and the answer says `question_cut`); then the other words outside quotes, by question
frequency times live text-field rarity `ln(1 + (N - n + 0.5) / (n + 0.5))`, greatest first.
`N` includes empty live texts; `n` counts texts containing the word, excluding removed and
replaced documents. Equal weights keep first occurrence; words with `n=0` come last.
Chosen words are searched in first-occurrence order and score once each. A quoted phrase ends
at its first omitted word; an unclosed quote is no phrase. More than 32 quoted words keep the
first 32. Short questions take the existing path without selection lookups.
The 256 cap is a guess: the longest legal development question has 199 distinct words.
Long-question selection costs one lookup per candidate per piece, plus a scan of those
words' document/count lists in pieces with removed documents, through wordindex's shared
`document_frequencies` function. Search then counts and looks up only the selected words. Coverage comes from committed totals,
including empty answers. List and dump stream their rows. Check deliberately verifies all
stored data. Store errors retain their kind, also when a word piece's read meets them inside
a search or a merge; malformed helper output is a helper death, not store damage. Deaths and
time-outs are counted apart in the place's row: a first death waits, a second is stored as
died, whatever time-outs lie between; time-outs wait for three attempts and then remain a
circumstance failure. Changing content or request resets both counts. A named limit: a
reading that died stays died when a later program would read the file (an upgrade whose
reader no longer dies on it, under the same maker), until the file changes or
a new index is made from the files; the store keeps one
record per key, so `--fingerprint-all` does not replace it either. A helper that could not
get the file's bytes says so (exit status 74 with the reason): the place is unopened with that
reason, nothing is kept and the next run tries again. A stored record whose kind or form this
program does not know is never used as an answer: where it would serve, the answer is the
failure `unknown-record` (the dump shows that status and nothing of the record's parts, a
search finds and shows nothing of them) and the record stays. The listing shows what the
place's row says: a row that already names such a record keeps its outcome there until its
file changes.

CSV, TSV, JSON and JSONL are served as standalone files and as supported ZIP members and EML,
MBOX and MSG attachments. The [extract reference](../extract/README.md) describes the readers
and their bounds.

Hits cite text from the serving record they already read for the title. Selection uses at
most two scans of that text, with one word retained at a time by the tokenizer apart from its
current Unicode combining sequence. Quoted phrases use positions across LF boundaries and
retain up to the longest selected phrase's worth of recent matching tokens. Selection tries
one exact matched token on each preferred line before extending the spans. It completes
preferred lines and includes nearby lines where they fit before trying repeated matches on
the same line. Each candidate set holds at most 256 spans. When a complete phrase span
cannot fit, matched token fragments provide evidence from its ends and intervening words.
For `csv`, `tsv`, `mail`, `mbox`, `zip` and `msg` records, citation selection reads the stored
`marks` part and includes the enclosing member heading (`Heading(1)` for containers) and column
header (`Heading(2)` scoped after the enclosing `Heading(1)`) for each cited section before
adjacent neighbor lines, using exact stored lines or byte-offset fragments.
A top-level mbox with a valid `field-messages` map (extract README, "Mails in a mailbox")
cites by mail. Over the whole text, the mails are ordered by how many distinct asked words
each holds, then how many of them stand in its subject or sender, then the rarer words, then
the newest day (then the later place). The first 20 keep their anchors apart from the
256-span cap, so a mail late in a large mailbox is not crowded out by earlier ones as strong.
Mails beyond them follow by the distinct words and strength of their kept anchors. The best
mail comes first with up to two anchors and every other mail one, and a cited line never
takes neighbours from another mail. For an unquoted question such a mailbox (a `.mbox`
file or one read as a mailbox, like Thunderbird's folders) is
ranked by its name plus the BM25 of its best single mail (each mail its own length, against
the ordinary field averages), so a mail holding all the words outranks words scattered over
many; the word positions come from the index and the mail stretches from the map, kept for
up to 64 served records per open index. Quoted phrases keep the whole-file score.
Ranking and the record format are otherwise independent of citation selection.

Citation selection uses up to 1,280 bytes of its working budget for citation entries,
including escaping. It tries up to five preferred match lines, neighbors from up to two
anchors, one secondary match and up to five incidental lines within 320 bytes. Headings and
meaning passages use the same byte budget and have their own selection rules.
The 4,096-byte ceiling counts the whole JSON hit and its newline, including escaping and
identity fields. A clipped line's offset is measured in its original UTF-8 bytes. Less
distinctive matches use complete lines where budget allows. When the hit with an empty
citation array already exceeds 4,096 bytes, the full identity is kept and the citation
array may use up to 512 bytes separately. Both measures take the index's commit number at its
longest (20 digits) for the budget and at its shortest for the exception, so a hit cites the
same lines whatever commit its index has reached; a hit whose identity leaves fewer than 20
bytes cites nothing.

The CLI exposes `--help`, `-h` and `help [command]`. For targeted `jsr text`, a caller may
omit the folder when the index records exactly one. `TextWindow::select` cuts the pinned
served record for `--around LINE` or `--lines START:END`, preserving raw line endings up to
64 KiB.
The [CLI reference](../jsr/README.md) covers argument forms and slice metadata.

A run that finds nothing to change commits nothing: no commit number, no new file. Folder
rows and place rows are written when their content differs: a file that cannot be read at
any run is tried at every run and by itself makes no commit. Rechecking an unchanged served
version keeps its record and words when the reader identity and all answer parts stay the
same. A forced `--fingerprint-all` recheck with nothing changed commits nothing. A recheck
after changed bounds or a recent modification may commit its place row once to retain the
latest attempt or clear the recent-file recheck flag; later unchanged runs neither commit
nor fingerprint or read the file again. These row updates join the next commit without
advancing the per-commit reading count. Changed places, outcomes and answers still commit in
bounded portions. Before opening the store for writing, the engine opens every word piece's magic and
footer through a read-only snapshot. Engine rows use form number 6, word pieces form 3 (since
Thai, Lao, Khmer and Myanmar letters are each a word). Row forms are checked before word
forms. Missing row form numbers
(indexes made before this marker), other row form numbers, and word pieces of another form
are reported as `form` (CLI exit 1), naming the component. `index`, `search`, `list`, `dump`,
`check`, `forget` and `drop` all refuse them. Malformed row markers, truncated or corrupt rows
and word pieces remain damage (exit 2); another store form remains `form` (exit 1).
Refusal precedes writer recovery, cleanup and publication,
so a refused index remains usable by the program that created it. A recorded folder that no longer exists does not
stop a run over the others; its places stay as they were and coverage counts them as not
seen. Coverage also names the folders whose last walk was incomplete (`folders_incomplete`).

Folders in listings, run processing and reports are ordered by native path bytes,
independent of their internal numbers or addition history. Places keep their existing order
within each folder. Equal search scores compare the displayed path (the path inside its
folder) as bytes, then the folder's path, before limiting the answers; the dump has the same
order, path then folder path. Coverage and forget report counts, with no folder-number order.
A stored cut, over-bound or died result is reused for the same reader version while none of
the lasting character, file and memory bounds is larger than the one it was made under;
lowering bounds starts no reader. Unreadable bounds do not serve.
`FolderSource::open` looks at the path without following links, opens it through sys and has
sys check the opened file before any fingerprinting or reader; a path replaced by a link or
by something that is not a regular file becomes unopened with a reason and is retried on the
next run.
A run binds every selected folder (`Source::bind_all`), each to the directory its path names
then, before it walks any folder or publishes a commit, and holds each binding, or the failure
to bind it, in memory only, until the run ends: on Linux the root is opened and must be held by
the system under the recorded path; its walks list it through the held directory with each
subfolder opened from the one above it (`Walk::checked`), and its files, for fingerprinting,
reading and recognition, are opened through it and checked by sys to lie inside it with no
link on the way. A directory put at the folder's path or above it during the run, a link or
an ordinary one, is not read in that run; a folder that cannot be bound is not seen and keeps
its places. Nothing of the binding is stored: the next run binds what the path names then.
Open directories are one per recorded folder of the run plus one per level of the current
walk path. Elsewhere the root and each subfolder must resolve to themselves (and again after
their listing), and files are opened by path as by `FolderSource::open`.
Platform guarantees and gaps are in sys's README.

A personal run records each working folder's canonical path and filesystem identity
when the look completes. The observation includes filesystems mounted below it on
Linux. The index keeps the existing place and folder row forms. An empty listing or
a missing directory can remove its rows when the chosen path still leads to the
recorded path and the nearest directory there is on the recorded, known filesystem.
If a Linux mount has the same type and source as an enclosing mount, its identity
also records the byte length of its mount point on that path. This distinguishes a
missing mount from its exposed parent after a completed look with this version.
It cannot distinguish a different filesystem with identical evidence mounted at
the very same point. When absence is uncertain, files keep serving. The rest of
a partially seen folder is reconciled.
Removal commits in portions and keeps the costly reading records.

## Resources and defaults

These bounds are guesses, supplied through `Options` / `Bounds`, not measured safe thresholds:

| Resource | Default | Small driver |
|---|---:|---:|
| places changed per walk commit | 50,000 | 7 |
| readings per commit | 5,000 | 3 |
| text bytes admitted per commit | 8 MiB | 16 KiB |
| helper ceiling (`--helpers`) | 4 | 4 |
| file bytes | 104,857,600 | same, caller settable |
| extracted characters | 10,485,760 | same, caller settable |
| helper allocation bytes | 536,870,912 | same, caller settable |
| helper milliseconds | 60,000 | same, caller settable |
| walk depth / entries | 64 / 10,000,000 | caller settable |
| recent modification interval | 2 seconds | same |
| word pieces per merge | 8 of one tier of size | up to 8 of any size, down to at most 2 at run end |
| bytes of word pieces one merge reads (`--piece-merge-bytes`) | 268,435,456 | same, caller settable |
| documents / distinct words of one word piece | wordindex's ceilings | 1,000 / 20,000 |
| pieces whose marks one search holds | 4 | same |
| files in level 0 of the store's table before a step merges them (`TABLE_LEVEL0_FILES`) | 32 | 3 (the store's `small()`) |
| listing page rows / recorded folders | 256 first, then four times as many per page up to 16,384 (a full page of places measured about 8 MB, of references about 3 MB; a page starts its range anew in every table run, so long listings use few pages) / 4,096 | same |
| piece cache pages | 128 retained pages of 16 KiB per piece (2 MiB) | same |

A run commits when either of the two per-commit bounds is reached. They were measured on
2026-11-16 (one machine
with other work, load 3 to 22, medians of two or three alternating runs), on 50,000 mails,
2,127 PDF and .docx files and 50,000 generated files of about 60 bytes, against
the earlier guesses of 200 readings and 64 MiB. The rule, fixed before the figures: the smallest
batch whose commit cost is within about a tenth of the fastest measured on every folder, with
peak memory at most about 300 MB above the guesses' and the longest stretch between two commits
(the work a kill can lose) a few seconds. Text bytes are the bound that decides for files with
text: on the mails, peak memory less about 100 MB was 25 to 30 times the bound (8, 32 and 64 MiB:
325, 960 and 1,708 MB), so a count alone let 2,000 documents take 730 MB where 200 took 232 MB. At 8 MiB the mails took 33 s instead of 89 s (4 MiB: 41 s; the
fastest, 32 MiB: 30 s), peak 325 MB instead of 150 MB, 364 MB written instead of 870 MB, at most
3.8 s between commits; the documents 14.7 s instead of 15.6 s at a lower peak (219 MB against
232 MB). The count decides for files with almost no text: 5,000 took 17.1 s (18.3 s in the first of
the two sweeps) against 50.3 s with 200 and 16.1 s with 10,000, with 1.8 s (1.9 s) at most
between commits. At 200,000 mails a first run took
169 s instead of 308 s, peak 378 MB instead of 189 MB, 2.3 GB written instead of 4.5 GB. The
same index results in every case; only commit numbers and piece boundaries differ.

The helper ceiling limits active readings. The run looks at each file in list order (decision,
opening, fingerprint) once a reading slot is free. It starts the reading and puts it in a
window bounded by the ceiling. It takes results from the head of the window and writes them
from one thread. A file whose content duplicates one still in the window waits and reuses that
record. The index, report and printed lines are the same for every ceiling. Before keeping
a reading, the engine checks the file again. A file that changed meanwhile waits for the next
run, leaving no record from that reading.

In `jsr index`, plain text (.txt, .md) goes through a long-lived helper. The lane's parent
deadline counts from sending each file. Its second read uses the same opened file and ordinary
file reads as fingerprinting. The parent bounds the pipe exchange separately. The helper arms
its own deadline when the request begins and reapplies the allocation bound per file. One
request is outstanding at a time and the parent checks its reply and acknowledgement. The
lane allows only the parts the plain reader writes. If the helper dies, times out, refuses
memory, reports unread input or breaks protocol, it is ended and the file is read again fresh
from byte zero. The fresh retry gets its own deadline.

The long-lived helper ends after 100 files. File 100's valid answer is kept before the helper
ends. The count follows the process as idle helpers move between reading slots. The index
command reaps its helpers before it exits.

Every other kind uses a fresh helper per file. A given helper command
(`enginetool --helper-cmd`) uses that route for all kinds. A fresh helper receives the parent's
open file as standard input and its time bound counts from its own start. Both routes cap
captured output and validate parts before admitting an answer. The shared validator accepts
record parts such as `field-author` for fresh and custom helpers. The executables `jsr helper`
and `fakehelper` limit allocations with cap.

Merge tiers are inferred from immutable piece length (16 KiB base, factors of eight; guesses).
A word merge therefore writes no table run just for its tier. A merge is chosen so that it
cannot fail on a ceiling: pieces are taken in order of name, each one that still fits, while
their lengths sum to at most the merge bound and the documents and distinct words stay within
what one piece may hold; the taking starts at the first piece from which two or more fit,
and with no such piece nothing is merged. A piece whose
documents are marked dead by half or more is written again alone, whatever its size. The
bound limits one merge's reading and writing, not the answers: a search reads all pieces.
The full page caches live until the search ends. With P pieces they retain at most 2*P MiB
of piece bytes, regardless of the pieces' lengths; filling a cache miss can temporarily
hold one additional 16 KiB page. The 128 pages retain the document-block and directory
streams of a 32-word common-word search, plus lengths, offsets and selected identities.
On first use of typed word expansion, a pinned index also allocates a small
table of verified reads of up to 60 bytes each. The table has 1,024 to 16,384
slots (at most 1,152 KiB on 64-bit targets). Lookup checks the reader identity,
piece ordinal, offset and range. Collisions evict a slot. No table is shared
between readers. Index checks and merges still read their own pages.
Wordindex separately retains at most 128 document/count pairs and 32 directory entries
per field list, one document's positions per list for phrases, and a 128-document lengths
window per piece being scored. No posting-list-sized search allocation is made.

Batches retain their documents and pending answers; all answer parts, including reused notes
and titles, count against the commit byte budget.
One file can exceed the commit budget but remains bounded by the per-file limits. After every
commit, a merge's included, the table's upkeep runs until no step of the table is due (of
record files at most one is written again). One tier merge is admitted per document commit; the end of a run that committed admits
another tier. Upkeep on request merges two pieces a call, within the same bound. Merges count a streaming output pass, then stream a
second pass through a two-chunk, 64 KiB channel into the store. Wordindex's document and word
offset bookkeeping grows with the merged counts, as its README specifies. Store staging,
manifest inventories and run indexes have the store README's costs; the walk retains pending
entries at each ancestor. The engine retains no whole listing, text collection or word piece.

## Table form (rebuildable version 6)

The single table key `engine-form` (UTF-8, hex `656e67696e652d666f726d`) holds exactly
four bytes of engine row form number 6 as a little-endian u32 (`06 00 00 00`). It is
written with the first complete engine commit and checked before interpreting any engine
rows. It covers folders, places, summary, references, dead-document marks and codes. An index
with no complete commit can be resumed without a marker; a complete unmarked index is
of another form. The marker is never rewritten by an unchanged run. Every opener (search,
list, dump, check, index, drop, forget) refuses an index of another row form unchanged
(`form`, exit 1). A new index is made from the folders.

All state is owned and written by store. Folder rows are `f` plus a big-endian u64 folder number.
Place rows are `p`, that fixed-width number, zero, then path components separated by zero bytes.
Word identities use the same fixed-width number followed by `/` and slash-separated components,
so wordindex's tie order within a folder is the displayed path order. Paths retain native bytes;
sys reverses the operating system's encoded byte representation. Invalid text is displayed
lossily with an additional hex field.

Values use little-endian u64 lengths/counts, i128 modification nanoseconds, then exact bytes.
Place values contain observed metadata, kind, outcome, seen/retry/recent state and attempted
fingerprint, plus an optional whole served version (size, time, fingerprint, record key and
field lengths). A summary row holds collection totals and exact outcome counts, including distinct failure
reasons. Its decoder bounds counts by the remaining encoded bytes; the store item-size limit
bounds its total size. Outcome-reason bookkeeping grows with distinct reasons, not text size. `r` plus a lasting record
key holds its byte cost. `c` plus a fingerprint holds place count, retained record count and
retained record bytes. References are maintained in the same commit as places. Dead documents
of a word piece are bits: `d` plus the piece's name, zero and a big-endian u32 block number
holds 512 bytes, one bit for each of 4,096 documents (bit `n % 8` of byte `n / 8` within the
block, lowest bit first), and `n` plus the piece's name holds the count as a little-endian
u64. Both leave in the commit that drops the piece. A search loads the marks of a piece when
it first needs them and holds those of four pieces. Place values carry separate reader-helper deaths and timeouts beside their request;
form 2 adds the reader key and recognition state described below. Form 3 adds a **pages
row** per place whose reader record key is not empty: `g` (no other row begins with it; the
summary row begins with `s`) and the place's key, empty value. It is written or removed
inside `put`, the one function every place row goes through, in the same commit, whenever
the old and new row differ in having a reader record key, so drop, forget, moves, copies and
removed files keep it right by construction. The recognition stage and the relabelling pass
range over these rows only, so a run over files without pages decodes no place row there.
`check` holds pages rows and places equal in both directions. A place row of form 3 ends in
a u64 flag: 0 for a place with no reader key and no recognition counts (nothing follows, so a
list without pages is as long as before the scans step), 1 followed by the reader key and the
recognition counts. Form 4 appends meaning state and last try when there is a served version.
Each is preceded by a u64 presence flag. State holds maker, cut (u64), passage count,
over-limit count, and a byte string of 32-byte group hashes in passage order. Last try holds
maker, cut (u64), and reason. The summary appends a count of entries keyed by maker string and
cut (u64). Each holds served places, passages, over-limit passages and a counted reason map.
The summary's document count is the number of eligible places.

`summary-worded` beside it counts the places whose own text has at least one word: that count,
then the summary's places, documents and two field lengths, each u64. It is believed only where
those four are the summary's, so what an earlier program, which passes over the row, wrote since
is noticed. Without a believed row the count is estimated from the outcomes, and the next run
that changes a place counts the places once. The row is no part of the engine form, and a missing
or old one is no damage.

Text records use record's lasting form, maker `<kind>:<version>` and canonical
character/file/memory bounds; time and walk bounds are not part of that key. Old maker results
remain stored until their content can be forgotten.

### Meaning stage

After recognition closes its runner, the [meaning stage](../meaning/README.md) walks waiting
places. In ordinary full personal slices the folders take turns, yielding after one waiting
place or after a page of ineligible rows. Their cursors share a single long walk's row
limit. The starting folder varies with the run number, including when light and full runs
alternate. Files of up to 12,800 words usually go first, interleaved with first groups of
waiting long books. Bounded full slices can publish one complete vector group as a searchable,
incomplete prefix, then revisit the outstanding books in rounds. Each round at most doubles
a book's admitted prefix. The waiting count includes every prefix. Roughly every fourth full
slice takes longer files first. When scans wait too and at least a minute remains, the early
turn still reserves time for scans.

One already chosen folder can be prepared first with `jsr folders first PATH`; clear it
with `jsr folders normal-order`. The chosen folder gets priority in reading and in full runs
of recognition and meaning. Roughly one quarter of full turns reserve normal ordering, so
other folders get a turn even while the chosen folder has a backlog. They can also use spare
time on priority turns. Priority changes no folder or exclusion decision. Unsliced runs,
light vector reuse and a stopped runner's probe keep their prior traversal. The summary
skips the meaning traversal when no place waits.

A light slice cannot make vectors. After a partial book is moved, copied or returned,
it can publish its already-kept beginning under the new live path without a model.
Recovery stops at the first missing group, even when later groups are already stored.
Each newly published prefix names its exact next group in optional table evidence, bound to
that place's served record and prefix in the same commit. A light turn tests that group's
pointer without opening the text. If present, it can publish a longer contiguous prefix
with its next gap, or the complete state, without starting a model. An unrelated later
group is not evidence that the gap is filled; a repeated group key can still occur at two
positions. A full turn with a known gap checks that the runner opens before reading the
text. Earlier indexes without the optional evidence retain the bounded pointer-range
look-up. Earlier readers can ignore the evidence without losing text, vectors or codes.
A replaced or completed place drops its old evidence, and `check` confirms existing
current evidence against the actual cut.

The ledger
checks staged vectors before kept vectors. The stage builds the codes from the bytes that
stand at each vector record key. `serve` checks admission of the place row, code rows and
summary before staging the state. A refusal leaves the new state waiting and the kept
records available. `put` owns the code rows and writes and deletes them with the place.
The key is `m`, SHA-256 of the length-framed maker and cut (little-endian u64 fields),
the place key without its initial `p`, then the zero-based group as big-endian u32. The
value is SHA-256 of the vector record key, followed by one 66-byte code per passage.
Unchanged fingerprint and state preserve the code rows without reading the vectors.
Replacing the served text record clears its state and retires its rows. Removal and drop
retire the rows in the same commit. Additions and deletions count toward the portion's
byte budget. The index report counts them in `code_rows_written` and `code_rows_deleted`.

`Index::search_meaning` takes a vector, its maker, and an optional set of place keys. It searches
the pinned commit and yields exact scores and byte ranges. `Index::search_meaning_code` walks
byte-bounded pages for the current maker and cut, including confirmed prefixes, and selects up
to eight groups per place and 1,000 total. The second pass scores every passage of the selected groups exactly, and the
command uses the exact pass for `--exact` and requests above 100 files. Code walking checks
row shape, coefficients and estimates, and compares the unfiltered passage count with the
summary. Selected rows must name their served vector records and cited text must give the
winning passage. `check` validates and recomputes codes for all served states, including
parked states, and detects orphan rows and well-formed byte changes. `dump` prints the codes of
each state whose passages it shows. Word search and exact search read no code rows.

`enginetool run <index> <folder>... --helper-cmd '<program and arguments>'` drives the same
engine, with `--maker`, `--maker-for kind=identity`, `--now <ns>`, `--small`, index options and
`--stop-after-disk-ops`. Command splitting is on spaces without quoting. `forget` and `upkeep`
also accept small/stop options. `figures <count>` generates files below the walk and readers,
and prints disk bytes and times for first/unchanged/ten-change runs, opening/search and upkeep,
the largest single upkeep step (table bytes read and written, word-piece bytes merged), the
table's files and bytes per level, the word pieces, and the most memory in use at once.
The opening/search measurement selects the first generated file by its unique numeric word.
The following common-word measurement searches `generated alpha` on the open index, counting
only that search's time and disk reads; these words occur throughout the generated files
(the ten changed files replace `alpha` with `changed`).
After these, a folder of `max(count / 100, 10)` files with one scanned page each goes through
the stage with a scripted reader, drawer and runner (`Engine::run_with`): bytes, time,
fingerprinted files, places the stage visited and pages recognised for its first run, nothing
changed and ten changed (`pages ...` lines).
It reserves a private temporary directory by exclusive creation (at most 128 name attempts,
a guess), writes only its own temporary store and removes it afterwards. `fakehelper` supplies all
hostile modes the checks need, including private `FAKEHELPER_STATE` for `once`.

`enginetool queries <index-dir> <questions.txt>` searches one question per line through the
real `Index::search` interface in one process, reporting per-question milliseconds, bytes
read through the store disk interface, total/median/maximum time and peak allocated memory.
It reads the supplied index and writes no index files.

`enginetool code-search <index-dir> <hex> [<n>]` times the code walk, second scoring and hit
construction across all folders, and reports their search counts and disk reads, including
table block requests and repeated blocks, on a read-only index.
`enginetool exact-search <index-dir> <hex> [<n>]` times the exact pass and hit construction on a
read-only index and reports scored places and passages and disk reads.
Both take 384 little-endian binary32 numbers as 3,072 hexadecimal digits and default to ten hits.

## Checks

`enginetool figures N` prints times, bytes and memory over N generated files, never a limit.
Measured in November 2026, one figure settled a default: at 100,000
files, a trigger of 4, 8 or 16 files in level 0 read less with nothing changed (99 to 109 MB against
128 MB), but made the first run 1.2 to 1.7 times and a run with ten changed files up to 4 times as
long as with 32. So 32 stays.

`cargo test --offline -p jsr-engine` checks decisions, snapshots, bounded frames, reuse,
retention, phrases, incomplete walks and the real helper interface. Python 3 is used only by
the generated protocol fixture. `tests/commits.rs` keeps the in-memory disk at every published
commit of a first run and a changed-folder re-run. Each state is resumed on both the same
folder and a later changed folder, comparing listings, stored records per place, dumps and
search answers with fresh indexes; it prints repeatable kill-point and resumed-run counts.
Feature `planted` enables the named contract faults;
`tools/planted.sh` requires an actual assertion failure for each. Normal builds ignore
`JSR_PLANT`. The slow checks additionally exercise real processes, bounded merges, retry sequences and
cost figures. Windows is compile checked.

Slow check: `sh crates/engine/slow/run.sh <empty-temp> [--full]` from the repository root.
Both runs exercise enginetool change/restart/hostile-helper cases, concurrency, merging, retry sequences and ceilings; sample/full use 30/300 swaps per kind and figures at 1,000/10,000 or 100,000/1,000,000 files. D1 needs readable Linux `/proc` identities and runs five-round hostile histories and samples three disk cut points (all cut points through success, up to 401, in full). D19 shares body text in the sample and uses 1,100 files with 33,000 distinct body words in full. D4 scans index-file bytes for leaks; no engine rows are decoded.

The runner owner's blocked-write deadline test and its `runner-answer-before-write` plant are
the scans part's slow check (`crates/scans/slow/run.sh`, crates/scans/README.md).


`tests/search_reads.rs` uses one fixed fixture:
32,768 documents, pieces each above 1 MiB, and 3/8/32 common query words. Through the
real Engine/Index/MemoryDisk interface, each search reads at most the sum of piece
lengths plus 1 MiB (one copy, rather than the earlier three-copy allowance).
`piece-cache-four-pages` must fail this test. This measures disk-interface bytes,
not physical-media traffic or allocation bounds.

The product supplies reader-owned default identities through `Options.reader_makers`;
explicit global/per-kind maker overrides retain precedence. Helpers carry an optional
`bounds` protocol part with reader bounds only; it is validated and folded into the
record key, not stored as an extra part. `marks` travels verbatim and is validated against
text. Its helper cap is `8 * chars + 8 MiB`, separately from text/metadata; this covers
all headings the character cap permits and the PDF page cap, even on blank pages.
An oversized or malformed part is damage; no marks are silently removed. The one exception is
evidence: an answer that fails only its evidence check (the evidence part's bound, UTF-8, or
`Evidence::parse` against its text) is kept without that part, as is one whose part has another
version. Its text still serves.

## Recognition stage and row forms 2 and 3

After the final reader commit, the recognition stage (`jsr-scans`, crates/scans/README.md)
processes the committed reader page lists of the places that have pages, found through their
pages rows (row form 3); the engine lends it its ledger (`run::ledger`:
one content's records, attempt rows, the place's coverage, serving, waiting, the checked
second opening, the byte budget and commits) and keeps the walk over the pages rows, the
relabelling pass and the last commit. Every place retains its uncomposed reader key independently of its served
text. New reader records do not replace a previous complete composition of the
same content. A composition (kind `composed`, rebuildable, crates/scans/README.md) becomes
a new word document and served version only when every page has a serving drawing decision
and every full drawing has a serving recognized record. Words, references, coverage and the
composition are published in the same commit, and no commit falls between a file's last page
decision and its text. A portion is 16 physical page decisions (a
guess), or the existing commit byte budget; attempts alone can make a portion. Reader
and recognition commits are deliberately separate. Pages that are already kept
need no attempt or new commit. This route adds no production dependency.

Drawing makers are `render 2`, `pictures 1`, `pictures slide-1` for presentations and
`pictures attachments-1-<hash>` for scans inside mail and ZIP. Their versions own drawing
settings (PDF 300 dpi, fitting to the largest whole dpi from 299 down to 150
under the pixel ceiling, and grey conversion included). A page still over at 150 dpi stays
`over pixels`; fitted pages are full, so compositions and coverage count them normally. Recognition version 3 owns
the fixed pipeline defaults in recognize's README. The explicit minimum line
confidence setting is a canonical little-endian f32: zero in production. Threads
and runtime are execution settings, outside model identity. The pinned maker
includes five model hashes, three dictionary hashes, recognition version and every
variable text setting. Full/no-text/died recognized records serve independently
of bounds. Complete drawings without a dpi note and failed drawings serve independently
of bounds; fitted full drawings (with `notes` exactly `dpi <d>`), over-pixel and died drawings
retry when any drawing bound rises. Lowered bounds keep their results. A raised ceiling can
select the same dpi again; recognition is reused whenever the pixels are unchanged.
A 300 dpi drawing has no note and never redraws merely because a bound rises. Raising chars only
recomposes. Without recognition options, the requested model is the maker of the
place's served composition; without one (a copy, a move), the content's
winner row, then the one model whose complete composition holds now, then the heavy model
with the most recognised pages for the place, ties to the smallest maker as bytes
(crates/scans/README.md, "The model"). Retained decisions for
that model recompose under the new bounds; if incomplete, its last composition keeps serving
while missing pages wait. This path opens no source and starts no drawing helper or model
runner. Serving records are selected before consulting attempt counts.

The choice of a page's drawing (R1) and which composition serves (R2) are the stage's rules,
stated in crates/scans/README.md: a composition names its reader record and each page's
decision in its `sources` and its key, and serves while those equal the current choice and
its `chars` serves; among several that do, the one the place serves now stays. Different
decisions therefore give different keys (the earlier known limit R3, a key collision, is gone,
and so is the reading of meaning from notes). `check` composes every composition again from
its sources under its own bounds and compares the bytes, and requires a `drawn` record of
each page line's outcome (R4, judging by notes, is gone).

The runner page deadline is **60,000 ms**, a guess above the P4 measured 14.350 s
one-thread p90 (programs/jsr-ocr README). Drawing setup and each individual page
use `bounds.ms`, default **60,000 ms**, the existing helper guess; progress resets
the helper timer, so it is not a whole-document deadline. An explicit lower
`ms` also lowers the runner deadline. Setup is confirmed before the document's
second opening. The engine opens without links, checks committed size/time,
reads bounded bytes, checks metadata again, then fingerprints that snapshot as
it sends it through part 5c's drawing route. Only a matching fingerprint enables
drawing. Changed/unavailable source bytes yield no new recognition and force a
reader recheck. A helper death or timeout ends and reaps that session; later
pages use a fresh helper with the same checked snapshot.

Row form **2** adds the reader key and physical-page recognition coverage to each
place, recognition totals to the summary, and page-attempt rows; form **3** adds the pages
rows (Table form). An attempt row
is `a`, content fingerprint (32 bytes), SHA-256 of length-framed stage, given,
maker and reset request. Values are exactly two little-endian u64 values: deaths
then timeouts. Drawing given is the page number; recognition given is the pixel
hash. The reset request includes reader/drawing/model identities and requested
bounds. Distinct contents, pages and pixel identities remain independent;
duplicate pages/copies make at most one attempt per run. Serving records always
win over reset counters. Two deaths keep `died`; timeouts never create a record,
and three stop attempts until a reset. Counts and all page records join the same
portion commit. `forget` removes their attempt rows with forgotten content.
Earlier row forms are refused before writing.

The owner's maximum wire payload is 153,720,013 bytes; the ordinary store admits
at most **67,108,864 bytes per whole encoded record** and 134,217,728 bytes per
upkeep input. A valid wire answer can therefore exceed what can be stored.
Encoding, validation and the whole-record size check precede admission. An answer
that cannot be kept whole is a death attempt, with its runner closed and reaped;
no truncated text or partial record is stored. Parent allocation failures are
run errors, not helper/runner deaths. Store errors unwind both owned processes.
Process-parent-death behavior is provided by the production runner's EOF watcher
and the drawing helper's EOF/per-page timer, not an index-side PID sweeper.

Retained scan records use the ordinary per-content reference bookkeeping,
including every model version, held bytes, pinned snapshots and physical upkeep.
`check` validates all known records, including unserved ones, and composes every
composition again.

An answer stays provisional until the next exchange confirms it or the runner's
stdin is closed and its output drained. A duplicate noticed during the next
request rejects the preceding answer and counts a death against those preceding
pixels; the interrupted request waits without taking that death. The last
recognition exchange is drained even when later physical pages are over pixels,
failed or already retained. Provisional answers also drain before a portion
commit and before reuse for identical pixels. EOF has a one-second drain bound,
followed by kill/reap on every path. A later file or portion starts a fresh runner;
other pages share the loaded model. On an answer
deadline after a complete write, the owner makes one destructive byte probe of
the already-abandoned input stream, waiting at most 20 ms (a scheduling guess).
A closed input is a death; a live but unresponsive input remains a timeout.
Incomplete writes are timeouts. This distinguishes input closed after a small
page fitted in the pipe without adding a system API or changing successful wire
requests. The process is always reaped after this probe.


The model runner uses **1 thread** by default: on a small page four threads were about 2.2 times as
fast but used about 4.6 times the processor time (17 November 2026).

File-kind selection uses extract's extension table, keeping indexing and recursive reading in agreement.

## Looks

With `Options.look` a full personal run ends with the stage `looks`: every served picture file of
its own, newest first, gets one record `look` (crates/record), made from its content once, so a
renamed, copied or moved picture needs nothing. Pictures inside mails, archives and documents
are left out. The pixels come from the confined drawing helper in colour, at most a million of
them. The model program sees nothing but them.

- A picture that cannot be drawn, or narrower than 64 pixels, is settled with a reason. One whose file
  changed waits for its next reading.
- The model program is started again after a failure. A picture it failed on is asked for once
  more after it took another, and only then settled; after three failures in a row the stage ends
  without blaming one.
- The stage gets a third of a slice at most, so that files which come meanwhile are soon found;
  the run then ends as one whose slice is over. No picture is begun with less than 8 seconds left.
- Finished ones are published every 15 seconds; a killed run repeats no more than that.
- `RunFacts.waiting_looks` counts what is left. `Index::looks` reads the directions.

A video (by its name's ending, up to 4 GB) is looked at in the same stage, in one order with the
pictures and counted as one of them: four frames, taken at (2n-1)/8 of its length by the
system's own programs (crates/scans, "Videos"), get a `look` record each, as pages 1 to 4 of its
content. Long ones get more later (below).

- A video is a place of kind `unread-kind`, a name, until all four are settled; then its kind is
  `video`, with the length in the field `video` of its reader record. It has no text and
  its outcome stays `unread-kind`. A changed one is a name again.
- The whole file is read once for its identity, after its first frame came out, so a video
  nothing here decodes costs a run some 0.1 s and no reading. It waits, with the reason in the
  stage's `stopped`, and is not counted as waiting work. After 200 such
  the rest is taken from another place in every run, and after 400 no more is tried.
  One that is not opened in time (10 s on Linux, 20 on Windows) waits the same way, as a drive may only be waking up; it counts as
  70 of them, so six at most are tried. A frame that takes too long once the video is open is settled without a look.
- Finished frames are kept one by one: a run that ends in the middle goes on with the next one.
  A copied or renamed video is read for its identity and not looked at again.
- One without a picture is settled in silence; when no frame can be read the outcome is `failed`
  with a reason. Neither is tried again.
- No video is begun with less than 20 seconds left.

### Long videos

A video of 2.5 minutes or more gets further looks, 12 in all, from 5 minutes on 36 and from 20 minutes
on 108, so that up to an hour some half a minute at most lies between two. Three times as many equal
shares have the middles of the ones before among theirs: pages 1 to 4 stay what they are, and
the further ones are pages 5 and up (`film::share`).

- They are the very last stage, `scenes`, and it begins once nothing else waits: every video can be found by its
  first four before any gets more, and the times told for the rest don't change.
- What is missing is seen from the looks themselves. Neither the place nor its record changes, so an
  index of an earlier version gets them too, and an earlier version reads this one.
- The newest video first, at most a third of a slice, one place after the other: a run that ends goes on
  with the next. No video is read whole again; each place counts only while size and time are those it was settled with.
- `RunFacts.waiting_scenes` counts the places left, not videos.

On 99 moments of films between 2.5 and 19 minutes, described by somebody who saw only that picture, among
98 films (28 December 2026), four places brought the right film first for 61 and among the first three
for 78, up to 12 for 75 and 89, up to 36 for 82 and 93. 108 were not measured.

On one core a picture takes 1.3 to 2.6 s, under load about 3 s; the program holds 530 MB.

## Photographed pages

With `Options.second` (the own reader beside Tesseract, route `cheap`) a full personal run ends
with the stage `photos`: picture files Tesseract is done with are looked at once more
(crates/scans, "Photographed pages"), newest first.

- It begins once nothing waits for reading, recognition, pictures or recordings, takes at most a
  third of a slice and begins no photo with less than 10 seconds left.
- Nothing is done while a chosen language, or one the run wanted, is none the own reader writes.
- The texts found get their vectors in the same run, or in the next one.
- Three failures in a row end the stage. A photo that ran out of time three times is given up. One
  that ended the reader is given up after two times; these count only once the reader worked on another photo, if
  they were fewer than three in a row, or when the stage stopped for it in three runs before: else the reader is to blame.
  The text stays Tesseract's in every case.
- After a stop the next run begins at another photo.
- `RunFacts.waiting_photos` counts what is left.

## Listening

With `Options.listen` a full personal run ends with the stage `listening`: what is said in
recordings (crates/listen) becomes the text of the file, found like any other text. It is no
second kind of search, and nothing of it runs or waits without that option.

- A recording is a place of kind `unread-kind`, found by name, until it was heard; then its kind
  is `sound`. Marks `page <n>` stand where minute n begins, counted from 1, and a citation says
  `Location::Minute`, counted from 0 as players do.
- Every minute heard is a record `heard` (crates/record) of the content. Minutes are published at
  least every 30 seconds, so a killed run loses no more than that and the next one goes on where
  it stopped. A renamed, copied or moved recording needs no listening.
- The newest comes first, after copies of one already heard. The stage takes at most a third of
  the slice and begins no minute with less than 12 seconds left. It has its own third beside that of
  the pictures, so neither keeps the other waiting; what is left makes the run end as one whose
  slice is over.
- A recording heard before that was renamed, moved or only touched has its words back right after
  the walk of the same run, also in a light one and without the model. It is known by its place, or
  by its size and time; no other is read for this. What left its place is a row (`L`, a hash of the
  place, its size and time) saved with the loss of the words, until a run met every folder: one
  that was cut or killed takes no words away for longer than the next run. Only when the time
  changed with the name do the words wait for the next listening.
- The regular check of contents reads recordings and videos too, but none before a whole period
  (`period_ms`, two weeks) since its last check, unless the file was touched, and none in a light run.
  One with other content of the same size and time is a name again and is met by its stage in the
  same run. One that cannot be read within `ms` stays as it is, as with other files.
- A recording of which not every minute was heard has the outcome `cut sound-minutes`. One with
  no speech ends as `no-text`, one that cannot be read as `failed`. Neither is tried again.
- One no program here decodes waits, and the run says why. So does everything while the model
  program fails. A minute it failed on is asked once more at once, and given up only after that and
  once the program took another recording.
- Heard words stay when the model is turned off. Once the file changes it is a name again until
  it is heard anew. Building a new index listens again.
- `RunFacts.waiting_sounds` counts what is left.
