# The lasting form, form 1

What is described here outlasts a version of the program (design D15): the marker, the framing
of record files, the outer form of a record, and the content of each kind of record. Everything
else in an index folder may change its form freely and is rebuilt. This text goes into
`crates/record/README.md`; changing it is a recorded decision of the maintainer, not a code
change.

Unless a kind says otherwise, binary numbers are unsigned and little-endian. Whatever is called text below is UTF-8; `given`,
`maker`, `bounds` and the content of parts are plain bytes unless a kind says they are text. A
"name" below is 1 to 64 bytes of lower-case ASCII letters, digits and `-`, written as one
length byte followed by the bytes. "Bytes" fields are written as a 4-byte length followed by
that many bytes.

## The marker

A regular file named `justsearch-index` directly in the index folder. Its content begins with
the 24 bytes `justsearch index folder\n`. A program ignores anything after them. A folder is an
index folder exactly if it holds a regular file of that name whose content begins so.

The marker's name appears in the folder only once its content is complete, and the marker is
never changed afterwards: it is written into a new file named `justsearch-index.new` (created so
that creating fails if that name exists), flushed, and then given its name by a hard link that
fails if the name exists; the `.new` name is removed afterwards. Nothing else is created in the
folder before the marker has its name. A stop on the way leaves a folder that holds nothing but
a regular file `justsearch-index.new` whose content is a beginning of the marker's content
(possibly empty). Such a folder is a first creation that was interrupted and is treated as
empty: the next writer removes that file and starts again. A reader treats it as an empty
index and changes nothing.

## A record file

A regular file directly in the index folder whose name begins with `rec-`. Its content is the 8
bytes `JSRECS01` followed by records, back to back, to the end of the file. Once it is named by
a commit, no byte of it changes; it is only ever removed whole. It can be read from start to end
with nothing else: after the header, and after each record, either the file ends or another
record begins.

## A record

| Field | Size | Meaning |
|---|---|---|
| `len` | 8 | the number of bytes that follow this field, the checksum included |
| `fingerprint` | 32 | SHA-256 of the bytes of the file content this record belongs to |
| `kind` | name | what kind of record this is |
| `form` | 4 | the version of this kind's content form |
| `given` | bytes | what exactly the stage was given, where that is less than the file; empty when it was the whole file |
| `maker` | bytes | the identity of what computed the record: its name, its version, every option that can change its result, and for a model the fingerprint of its weights |
| `bounds` | bytes | the bounds it ran under |
| parts | the rest | zero or more parts, each: a name, an 8-byte length, that many bytes; in ascending order of name (compared as bytes), no name twice |
| `checksum` | 32 | SHA-256 over every preceding byte of the record, `len` included |

The **key** of a record is its bytes from `fingerprint` through `bounds`. A key begins with the
fingerprint of the file content the record belongs to, so "is this record still needed" is one
question for every kind, also for kinds a program does not know: is that content in the list?

Rules that hold for every kind and every later form:

- A record is whole in itself. Whoever reads one checks, in this order and before taking memory
  for it: that `len` fits in what is left of the file and under the reader's own bound; the
  checksum; that the fields and parts fill the record exactly; and, when it was asked for by key,
  that the key is the one asked for. The form sets no largest record; the reader's own bound is
  a value of the program (the store's README states its default).
- A record is never changed under its key. Records are added and removed, nothing else.
- Copying a record is copying its bytes. Whoever copies does not need to understand the kind.
- A part a program does not know is skipped when reading. Anything an older program must not
  ignore is not a new part: it is a new kind (another `kind` name, or another `form` number).
- A program does not use a record whose `kind` and `form` it does not know. It can still read
  its length, key and checksum, tell whether it is needed, copy it and remove it.

What a reader calls **damaged**: a length that does not fit; a checksum that does not match; a
name that is not a name; fields or parts that run past the record or leave bytes over; parts out
of order or twice; a record file that does not begin with its 8 bytes or ends inside a record.
A damaged record is never handed out, in whole or in part.

## Kind `text`, form 1: a text record

What a reader hands over for one file content (design D4).

- `given`: empty.
- `maker`: the reader's name, a space, its version, as text, for example `pdf 1`. A reader's
  version changes whenever its result for any file can change.
- `bounds`: the bounds that can shape the result, as text: `name=value` pairs joined by `;`,
  names in ascending order, values in decimal without leading zeros, for example
  `chars=10485760;file-bytes=104857600;memory-bytes=536870912`. A time bound is not among them: a
  result that depended on time is never kept as a record.

Parts:

| Part | Content |
|---|---|
| `outcome` | required. Text, exactly one of: `full` (read in full); `cut <bound>` (the text is incomplete because of the named bound: a beginning, or with parts left out as the notes say); `failed <reason>` (no text; the reason in words: at least one byte, no line break); `over <bound>` (no text: the named bound was reached before any could be given); `died` (no text: the reader ended without an answer, more than once); `no-text` (read, and nothing readable is in it). `<bound>` is one of the names in the record's `bounds`, after exactly one space |
| `text` | present exactly when the outcome is `full` or `cut`: the text. Every position anywhere in the program is a byte offset into this text |
| `field-<name>` | optional, any number: a field the reader found, as text. Every part whose name begins with `field-` is a field and is known to form 1, whatever follows the prefix; the readers of today write `field-title` |
| `marks` | optional, only with `text`: one mark per line, as described below |
| `notes` | optional: what the reader remarked, one remark per line |
| `to-recognize` | optional, with any outcome including `no-text`: physical page numbers the reader left for recognition, as described below |

The optional `marks` part is UTF-8 text. Each line ends in a newline and has exactly
`<offset> page <physical-page-number>`, `<offset> heading <level>`, or
`<offset> after-pages`, separated by single spaces. Numbers are decimal without leading
zeros; page numbers start at 1 and heading levels are 1–6. Offsets are byte offsets into
`text`, in ascending order (equal offsets are allowed), on UTF-8 character boundaries and
at most the text's byte length. A program skips mark kinds it does not know; their offset
and kind name still obey these rules. A record without text has no `marks` part.

In a presentation a `page` mark gives the slide's position in the presentation list.

The optional `to-recognize` part is UTF-8 text: ascending, distinct physical page numbers,
at least 1, one per line, each terminated by LF (`0a`). Each number uses only ASCII digits,
without leading zeros; there is no fixed integer-size limit. An empty part is an empty list.
CRLF, an unterminated final line and blank lines are refused. Comparing decimal lengths and
then bytes avoids a platform-dependent page limit. It has no dependency on `text` or `marks`:
a wholly scanned file can have `no-text` and still list every page. An older form-1 reader
skips this part. LF and canonical decimal give each list just one encoding.

PDF page marks give physical page numbers, including blank pages and pages emptied by
header/footer removal. The last page span ends at `after-pages` when nonpage text follows;
a title before the first page lies outside the pages too. Recovery by scanning uses recovery
order, stated in notes. DOCX heading marks follow paragraph semantics, including headings
inside tables and cited notes; literal `#` text is no heading. Marks describe stored text,
including cuts, and are never word positions.

A record whose outcome is `full`, `failed` or `no-text` serves under any bounds. A record
cut or over a reader's own bound serves while its maker is unchanged, whatever the program
bounds: reader bounds change only with its version. Reader bounds are carried beside the
program bounds as canonical pairs, named `<reader>-<name>` for the reader that made the record. For a cut/over at a program
bound, or `died`, none of the program bounds may be larger than those carried by the record.
When both a reader bound and `chars` remove text, `cut chars` names the bound whose raising
can yield more text; notes name both. Warnings alone do not imply incomplete text.

Form 1 is kept: a beginning is a case of incomplete text, so old cut records remain true.
No program outside this repository reads records (there are no users yet).

A `text` record with a right checksum is still refused as **not in form** if `given` is not
empty, `maker` is not text or holds ` + ` (a reader's maker never does; the composed text of an
earlier program did, and a composition is no longer a text record: it is the rebuildable kind
`composed`, crates/scans/README.md), `bounds` is not as described, a required part is missing, `outcome`
is none of the above or names a bound the record does not carry, `text` is present or absent
against the rule, or `outcome`, `text`, a field, `marks` or `notes` is not valid UTF-8, or marks or `to-recognize` violate the rules above. Parts with other
names are skipped and never looked into.

### The evidence part (version 5)

A top-level reading may carry the optional part `evidence`: what its reader says about the text
beyond the text itself. Word, Excel, PowerPoint and PDF readers write it and name its version
in their maker (`docx <v>-r<closure>-e5`, `xlsx <v>-r<closure>-e5.<n>`, `pptx <v>-r<closure>-e5`,
`pdf 4-e5.6`, where the last number is the reader's own revision). A reading with nothing to say
has no part, and an embedded reading never carries one. It is UTF-8 text, every line ended by
LF, in this order:

- `evidence 5`. A part of another version is not read. Versions 3 and 4 also held where the text
  was drawn (pages, boxes, runs and the state of their glyphs). Nothing used it: the trial of a
  check for hidden PDF text named too many ordinary pages (2026-12-15). It went with version 5.
- `text <64 lowercase hex>`: the SHA-256 of the record's `text` (of empty text when the
  record has none). Offsets are never paired with another text: a part whose hash differs
  is refused (`check` reports it as damage).
- `bare <page>`, ascending: a page of a PDF, read to its end, whose own stored text holds no
  index word. The default recognition reads these pages.
- `hidden <start> <end> <tokens>`, ascending and not overlapping: a byte range of `text` (on
  character boundaries, `start < end`) that the file itself hides in its default view, and why:
  a comma-separated list of the Office tokens below. Text in no `hidden` line is not thereby
  shown.

The part stays within `MAX_EVIDENCE_BYTES` (16 MiB, a guess: a quarter of the store's default
record bound). The first line that does not fit and every later one are left out. The text is
never shortened for evidence.

Office tokens (crates/office/README.md), each only where the file alone decides it: Word
`vanish` (hidden text, resolved from the document defaults through the paragraph and character
styles to the run), `tiny` (every size that applies under 1 pt), `same-colour` (explicit white
with no shading, highlight, table, text box, drawing or page background that may lie under it);
Excel `hidden-sheet`, `hidden-row`, `hidden-column` (also of height or width 0), never
`same-colour` (a named limit: a cell's shown colour depends on number formats, conditional
formats, themes and style defaults, which are not modelled). OpenDocument sheets use the same three sheet/row/column tokens only for explicit, unambiguous saved display properties; PowerPoint `hidden-slide`,
`hidden-shape`, `off-slide` (its own unturned frame wholly outside the slide); `not-in-view`
(shown only beside the canvas: Excel comments and headers and footers, PowerPoint speaker notes
and comments).

The part is not judged by `text()`; `Evidence::parse` checks it against the text. The helper
protocol and `check` use that check. A program that receives a part failing it keeps the reading
without the part.

## Kind `recognized`, form 1: a page's recognized lines

One record per page's pixels and model, written only when pixels were handed to the model.
The same pixels on two pages of one file content share a result; different file contents do not.

- `fingerprint`: SHA-256 of the file content, as for every record.
- `given`: exactly 32 bytes, SHA-256 over width, height and channel count, each an unsigned
  4-byte little-endian number, followed immediately by the pixel bytes supplied to recognition.
  Dimensions and channel count are part of the preimage so different pixel shapes do not alias.
- `maker`: UTF-8 text with this exact serialization (angle brackets denote substitutions):
  `ppocr6-small;line-finder=<hash>;line-reader=<hash>;text-line-orientation=<hash>;dictionary=<hash>;recognize=<version>`
  followed by zero or more `;setting-<name>=<value>` pairs, ascending by their complete setting
  names, with no repeated name. Each hash is the SHA-256 of that model file, 64 lowercase hex
  digits. The version is a nonempty token of ASCII letters, digits, `.`, `_` and `-`, naming
  the version of `recognize`. Each complete setting name obeys the outer name rule. Values
  are the setting's canonical bytes encoded as lowercase hex (two digits per byte, empty
  allowed); `recognize`'s version defines those bytes. Every setting that can change the text
  is included, including defaults. Fixed order and hex values avoid separator escaping and
  let arbitrary setting bytes have an unambiguous identity. The runtime's version is excluded;
  the runtime's name and version go in `notes`. Changing runtime without changing this maker
  requires the recognition sameness check to produce exactly the same lines on every
  development picture; this record reader cannot establish that or the completeness of settings.
- `bounds`: empty (zero bytes). Any nonempty bounds are refused as not in form.

There is one key per file content, pixels and maker. The pixel ceiling acts before recognition,
in drawing, so no bound shapes the recognition result. The first stored record stands (D5).

| Part | Content |
|---|---|
| `outcome` | required UTF-8 text: exactly `full`, `no-text` or `died` |
| `text` | present exactly with `full`: UTF-8 lines in reading order, each terminated by LF |
| `lines` | present exactly with `full`: binary entries in the same order, one for each text line, as below |
| `notes` | optional UTF-8 text, including the runtime's name and version |

Each `lines` entry is exactly 36 bytes, with no count, padding or header: eight unsigned
4-byte little-endian pixel coordinates `x0,y0,x1,y1,x2,y2,x3,y3`, then one little-endian
IEEE-754 binary32 confidence. The corners are top-left, top-right, bottom-right, bottom-left
of the text line, in the supplied image's coordinate system (origin at the image's top-left,
x to the right, y down). Coordinates describe pixel edges; coincident corners are allowed.
No polygon shape or image-extent check is possible from the pixel hash alone. Confidence
must be finite and between 0 and 1 inclusive; either representation of zero is allowed.
Unsigned coordinates retain exact pixel positions; binary32 confidence keeps the model's
precision. Fixed-size entries need no additional framing.

The text has no CR bytes; LF delimits lines, including an empty line. Empty text and empty
`lines` are allowed together with `full`. The number of LF bytes equals the number of binary
entries. Thus every geometry is associated with exactly one stored line, without offsets or
an additional index. `no-text` and `died` have neither part. A time-out is never kept.

A checksum-valid record is refused as **not in form** if `given` is not 32 bytes, `maker` or
`bounds` is not as described, `outcome` is missing or not listed, `text` or `lines` is missing
or extra against the outcome, text or notes is not UTF-8, text violates its line rules,
`lines` is not a whole number of 36-byte entries, its count differs from the text line count,
or a confidence is nonfinite or outside [0,1]. Parts with other names are skipped, without
examining their bytes. The reader cannot recompute `given` without the pixels or the maker's
hashes without the model files.

`full`, `no-text` and `died` serve under any bounds while the maker is unchanged, for the same
file content and pixels.

## Kind `recognized`, form 2: a cheap first reading

As form 1 (`given`, `bounds`, `outcome`, `text`, `lines`, `notes`), with a cheap reader's
maker and what it measured. Older programs treat the form as unknown.

- `maker`: `tesseract <version>;program=<token>;language=<lang>[+<lang>]...;data=<64 hex>[+<64 hex>]...;oem=<n>;psm=<n>`:
  the version of this program's steps around the reader (invocation, lines), the
  reader's own version, its languages and the SHA-256 of each language's data file, in order.
- `notes`: optional; with `died`, why: `died twice`, or `time-out limit: three time-outs` (a
  page whose reading timed out three times is kept as `died` with that note and not tried again).

Earlier programs also kept a part `signals`, what the reader measured of the page. It is opaque.

## Kind `drawn`, form 1: a page's drawing decision

One record per page whose drawing was decided; the lasting link to its recognized pixels.

- `fingerprint`: SHA-256 of the file content.
- `given`: the physical page number as UTF-8 text: ASCII decimal, no leading zeros, at least 1,
  with no line terminator and no fixed integer-size limit.
- `maker`: UTF-8 text, exactly `render <version>` or `pictures <version>` with one space;
  version is a nonempty token of ASCII letters, digits, `.`, `_` and `-`.
- `bounds`: exactly `file-bytes=<n>;memory-bytes=<n>;pixels=<n>`: these three names in this
  order, each value ASCII decimal without leading zeros (zero allowed, no size limit).
  Missing, extra, repeated or reordered names, including the former `pixels=<n>` alone,
  are refused as not in form.

| Part | Content |
|---|---|
| `outcome` | required UTF-8 text: exactly `full`, `over pixels`, `failed <reason>` or `died` |
| `pixels` | present exactly with `full`: 64 lowercase hex digits, the page's `recognized` record's 32-byte `given` |
| `notes` | for `render 2` and later numeric render versions only: optional, only with `full`, exactly `dpi <d>` with d in 150..299, ASCII decimal without leading zeros or a terminator |
| `size` | optional, only with `full` (written from 2026-11-19): `<width> <height>` of the drawn pixels, decimals of at least 1. A drawing kept before has none: its size is unknown, never guessed |

A failed reason is at least one UTF-8 byte, with no CR or LF, after exactly the prefix
`failed `; it has no further size limit beyond the enclosing record's bound. This uses the
same rule as a text failure and avoids inventing a reason vocabulary. A time-out is never kept.
A `full` drawing without a dpi note and a `failed` drawing serve under any bounds.
A fitted `full` drawing with a dpi note, `over pixels` and `died` serve only while none of
the three bounds is raised, with the same file content, page and maker. A 300 dpi drawing
has no `notes` part; a fitted drawing is `full`, not `over pixels`.

The drawing maker must guarantee that for the same bytes, page and maker, a `full` result
without a dpi note names the same pixels whatever the bounds; with a dpi note, this holds
for the same bounds. A `failed` result names the same reason whatever the bounds. A maker whose
output can change gets a new version. Thus unfitted full records for one page agree on pixels,
and failed records on reason;
among serving records of different outcomes the recognition stage chooses by its rule R1
(crates/scans/README.md).

A checksum-valid record is refused as **not in form** if `given`, `maker` or `bounds` is not
as described, `outcome` is missing or not listed, or `pixels` is absent, extra or not 64
lowercase hex digits against the rule. A `notes` part for `render 2` or later must follow
the dpi rule above, including its restriction to `full`; otherwise it is not in form.
The checker validates this form but cannot check whether d is the right fit:
the record keeps only a pixel hash, not the page geometry or pixels. Missing notes cannot
be distinguished from an unfitted drawing. Parts with other names are skipped without
examining them; `notes` stays opaque for `render 1` and all `pictures` makers.
These are form refusals, distinct
from outer damage; length, checksum and outer framing are always checked first.

## Kind `vectors`, form 1

One record holds one group of 1 to 64 passages of the served text under its cut. Group
`g` starts at passage `64g` (numbering from zero). Only the last group can have fewer than
64 passages. A record is written only after the maker has answered every passage and every
answer has been accepted.

- `fingerprint` is the SHA-256 of the file content.
- `given` is exactly 32 bytes, the SHA-256 of the bytes of the `sources` part.
- `maker` is UTF-8 text of the form `<name>;model=<64 hex>;tokenizer=<64 hex>;embed=<version>`
  followed by zero or more `;setting-<name>=<hex>` pairs. The maker name and each complete
  `setting-<name>` obey the outer name rule, and the setting suffix is nonempty. `model` and
  `tokenizer` give the SHA-256 of the model and tokenizer files in lowercase hex. `embed` is a
  nonempty token of ASCII letters, digits, `.`, `_` and `-` naming the version of the steps
  around the model, including tokenizing and pooling. Setting names are strictly ascending in
  byte order and never repeat. Setting values encode the canonical bytes as two lowercase hex
  digits per byte, including the empty value. The maker includes every setting that can change
  a vector, including its default. The form judge checks the serialization and accepts any
  maker name in form.
- `bounds` is empty. The passage limit belongs to the maker's settings and the text cut.

Parts in the group's passage order use the following encodings. Binary parts have no padding,
headers or terminators beyond the fields shown.

| Part | Content |
|---|---|
| `sources` | Required. Exactly `k × 32` bytes for `k` from 1 to 64. Each entry is the SHA-256 of the UTF-8 passage text given to the model. Equal hashes may repeat. |
| `numbers` | Required. Exactly one unsigned 4-byte little-endian count `n` of numbers per vector, from 1 to 4,096 inclusive. |
| `vectors` | Required. Exactly `k × n × 4` bytes. Each vector is `n` consecutive IEEE-754 binary32 numbers in little-endian order. Every number is finite, both signs of zero are allowed, and each vector passes the length rule, which is this computation and nothing else: each number widened to IEEE-754 binary64 and squared in binary64; the squares added in binary64 in the stored order, starting from zero; `L`, the square root of that sum in binary64; `d`, the absolute value of `L - 1` computed in binary64; the vector passes if `d <= 1e-3`, where `1e-3` is the binary64 value nearest to one thousandth; every operation, the square root included, rounds to nearest, ties to even (IEEE-754's default). |
| `tokens` | Required. Exactly `k` unsigned 4-byte little-endian counts, one per passage, for the tokens before the limit. Each count is at least 2. The form imposes no upper limit beyond the unsigned 4-byte encoding (`4,294,967,295`). |
| `notes` | Optional UTF-8 text, including the runtime name and version, threads and device. Empty text is allowed. |

The form fixes the precision and states the count (D15). The length rule names its arithmetic so that every reader gives the same verdict for the same bytes: a vector within about 1e-13 of the tolerance's edge is judged by that computation, not by the exact real length (which would need exact arithmetic for a rule whose bound is a screen against gross faults, not a measured limit). The 4,096 maximum for `n` bounds
the vector data a reader handles per record. Two tokens are added to each passage. This maker's
runner answer rule bounds the token count. Notes are optional as for `recognized`.

After the outer record checks pass, a record of this kind and form is refused as **not in form** if `given` has
the wrong length or digest, the maker serialization is invalid, `bounds` is nonempty, or a
required part is missing. It is also refused if the size or count in `sources`, `numbers`,
`vectors` or `tokens` violates the table, any number is NaN or infinite, any vector fails
the length rule, any token count is below 2, or `notes` is invalid UTF-8.
Parts with other names are skipped unexamined. Other forms of `vectors` are opaque and their
content is never judged.

## Kind `look`, form 1

What a picture model made of one page of a picture, or one frame of a video (its number from 1 is
the page): a direction, or why there is none.

- `fingerprint` is the SHA-256 of the file content; `given` is the page from 1 as an unsigned
  4-byte little-endian number; `maker` is UTF-8 text naming the model, its files and the steps
  around it; `bounds` is empty.
- `values`: 1 to 4,096 signed 8-bit numbers, not all zero. Only the angle between two directions
  of the same maker means anything.
- `none`: instead of `values`, UTF-8 text of 1 to 200 bytes without control characters: the
  picture gives no pixels, for good.

A record with both parts, with neither, or with a value outside these bounds is not in form.

## Kind `heard`, form 1

What a speech model heard in one minute of a recording. The text people search is a `text` record
made from all heard minutes of the file; these are what lets a stopped run go on where it was.

- `fingerprint` is the SHA-256 of the file content; `given` is the minute from 0 as an unsigned
  4-byte little-endian number; `maker` is UTF-8 text naming the model, its files and the steps
  around it; `bounds` is empty.
- `words`: 1 to 2,000 lines `<start> <word>`, each ended by a line feed. `start` is the word's
  beginning in milliseconds of this minute, below 60,000 and never falling; a word has 1 to 200
  bytes of UTF-8 without white space or control characters.
- `none`: instead of `words`, UTF-8 text of 1 to 200 bytes without control characters: nothing in
  this minute can be kept, for good.

A record with both parts, with neither, or with a value outside these bounds is not in form.

## The stored examples

`crates/record/examples/` holds record files that every later version must still read or refuse
as described, each beside a plain description of what it must yield: text records of form 1
with each outcome and with `to-recognize` (including `no-text`); recognized and drawn
records with every outcome, nonzero line coordinates, and linked pixel identity; a record of a kind no program knows; a text record with a part form 1 does
not know; and damaged ones (a changed byte, a file cut inside a record, a length too large, a
wrong checksum, parts out of order). They are added to, never changed. Once, on 2026-11-17, two
were renamed by the maintainer's decision: the composed text records of the earlier form
(`text-composed`, `text-composed-cut-pixels`) became the refused examples
`not-in-form-text-composed` and `not-in-form-text-composed-cut-pixels`, their descriptions saying
so. The `vectors` examples cover groups of one and 64, repeated passage hashes, a maker name
unknown to the program, an opaque later form, and the form refusals above. A test reads each
example and compares what it yields with what its description says.

## Interface and limits

`encode` accepts a key and ascending parts and returns record bytes; `Record::read` borrows
bytes and returns checked outer fields and parts, or `Damage`. It checks length and checksum
before allocating part descriptors. The bound is supplied by the caller (the example reader
uses the guessed default of 64 MiB per record). It does not allocate the record body.
`known()` is the one view of stored text: it answers for a `text` record of form 1 and for a
composition (`composed`, form 1 or 2, composing version `1`, `2-lf` or `3`, for container drawings `attachments-1` to `attachments-3`). `text` validates
either, returning its text or `NotInForm`; other kinds, forms and composing versions return no
text.
`validate()` validates any supported kind/form and returns whether it is supported; unknown
kinds and later forms return false without interpreting their bytes. `Record::known_part`
identifies known parts for that kind; the free `known_part` function remains text-specific. `RecordFile` walks borrowed file bytes; `file` frames byte copies. No product
code in this part opens files. No time or network is used.

Typed views of the page records: `Record::drawn` and `Record::recognized` validate the record
and return its page or pixels, maker, bounds and outcome as a closed set (`Drawing`: full with
pixels and its dpi note, over pixels, failed with reason, died; `Recognition`: full, no-text,
died), or nothing for another kind or form; `Drawn::encode` and `Recognized::encode` write them
back (no notes but a drawing's dpi). `Bounds` is a key's bounds as name and value pairs. They
read and write the forms above and change none of them.

`Record::vectors` validates form 1 and returns the maker, passage hashes, count per vector,
flattened vectors in passage order, token counts and optional notes. It returns nothing for
another kind or form. `Vectors::encode` takes the file fingerprint, derives `given` from the
passage hashes and writes the typed fields byte for byte. To preserve opaque parts while
copying a record, copy its outer bytes. The `record-vector-norm-unchecked` planted fault skips
the vector length check.

The kind `composed` is not part of the lasting form: it is rebuildable and described where it
is made, crates/scans/README.md. This part reads and writes it (`Record::composition`,
`Composed`, `Sources`, `PageSource`) because every reader of stored text takes text through
`known` and `text`. `validate` refuses a `composed` record of form 1 that is not in that form,
and answers false (not judged) for an unsupported form or composing version. With the planted fault
`record-composed-maker-unchecked`, a `text` record whose maker holds ` + ` is not refused.

The optional `planted` feature reads the same `JSR_PLANT` variable as the store. With
`record-checksum-unchecked`, `Record::read` deliberately skips its checksum check; with
`record-reads-other-content`, a part's content is handed out one byte short. The store's
`planted` feature enables this feature too. Without it, no fault-injection code is compiled.

Slow check: `sh crates/record/slow/run.sh <empty temporary folder> [--full]` from the
repository root. Both modes run A1's independent lasting-form decoder, stored and constructed
examples, damage refusals and byte-preserving copies; this small corpus needs no larger full
run. A1 reads this part's documented record-file layout. Builds and logs stay in the folder.
