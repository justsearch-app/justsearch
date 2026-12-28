# extract

One call from a file path to its text, whatever the format. The only place that knows which
reader serves which file.

- In: a path and `Limits`, or `extract_file(File, Kind, &Limits)` for an already-opened file.
  The opened-file entry seeks to the start and never opens a path; it returns the same reader
  result as the path entry. It does not close or take ownership of standard input itself.
- Out: `Extracted { kind, title, author, text, outcome, bounds, marks, to_recognize, truncated, warnings }` or `Failure { kind, reason }`.
- Kinds: Word (`docx`, `docm`, `dotx`, `dotm`), spreadsheets (`xlsx`, `xlsm`, `xltx`, `xltm`),
  presentations (`pptx`, `pptm`, `potx`, `ppsx`, `potm`, `ppsm`) through the office crate;
  binary Office 97–2003 Word (`doc`, `dot`), Excel BIFF8 (`xls`, `xlt`) and PowerPoint
  (`ppt`, `pot`, `pps`);
  OpenDocument text (`odt`, `ott`, `fodt`), sheets (`ods`, `ots`, `fods`) and slides
  (`odp`, `otp`, `fodp`) through office; `.pdf` through pdf. Plain text includes
  `.txt`, `.md`, common configuration and documentation extensions, and names like
  `README` and `LICENSE`. Source files and build files use the same decoder and bounds
  with kind `code`. Names and extensions ignore case. The same routes apply to members
  of containers when those containers are read.
  `.eml`, `.msg`, `.mbox` and `.zip` contain inline readings of their attachments, messages and entries.
  Calendar/contact files, saved web pages, notebooks and small untitled notes are described below.
  Other unsupported names are not opened.
- Pictures: `.jpg`, `.jpeg`, `.png`, `.tif`, `.tiff`, static opaque `.webp` (case ignored) are kind `picture`, maker
  `picture 2` (inside another file still `picture 1`). The pictures crate counts pages from headers/directories without decoding pixels.
  A readable picture normally returns `no-text` and every physical page in `to_recognize`.
  Unreadable headers or directories fail. A JPEG missing its end marker after the first
  scan starts still goes to OCR, with a warning and `cut picture-incomplete` (bound
  `picture-incomplete=1`). A complete JPEG may have trailing data. The helper applies
  the same file-byte, allocator-memory and process-time bounds as for other readers.
- A static opaque WebP follows the same recognition choice and bounded helper as a JPEG.
  Its EXIF rotation is applied. An animation or a declared alpha channel is not represented
  as one opaque page; the reader gives the specific reason.
- iPhone photos: `.heic` and `.heif` files of their own are kind `picture`, with `heif` set in the
  reading (part `field-picture-format`), and are one page to recognize. Only their structure is
  read here; pixels come from a program of the system (scans README, "iPhone photos"). A copy
  whose picture data ends early warns and is `cut picture-incomplete`. Inside mail, ZIP and
  other containers these photos stay names, so no container is read again for them.
- UTF-8 iCalendar (`.ics`) reads event, task, journal and availability details, including
  organizers, attendees, contact names, addresses, places and links. UTF-8 vCard (`.vcf`)
  includes names, organisations, addresses, websites, contact fields and notes. Both
  unfold lines, unescape text and keep compact dates alongside a readable spelling.
  Attachment names and web links can be searched. Nothing is scheduled or followed.
  A complete standalone calendar with one event may also name its directly saved
  location in the Reader header. This is separate from the searchable text, not
  a current venue or schedule. An absent, unsupported, repeated or long location,
  another event, an incomplete reading or an embedded file supplies no such detail.
  New properties, extension values and labels remain searchable. The reader skips
  record IDs, synchronization and encoding details, alarms, time zone rules,
  keys and inline media. Encoded or legacy fields can be omitted with a note.
- A saved web page (`.mhtml`/`.mht`) uses the declared local HTML part and the normal MIME
  transfer, charset and HTML readers. A stylesheet, alternative page or a named resource
  in the same file is not the page. The saved subject and HTTP(S) addresses
  of the archive and selected page remain searchable. A missing or ambiguous declared root is reported.
- Notebook formats 2 through 4 (`.ipynb`) read saved cell sources, including raw
  export text and unfamiliar cell types. Text annotations such as tags and
  author names follow the sources. Explicitly hidden sources, cell outputs,
  execution details, widget state and attachments stay out of this view.
  No code runs.
- An otherwise unrecognised, non-hidden physical basename with *no suffix* is tried as
  a plain note only up to 1 MiB. It must be valid UTF-8 or BOM-marked UTF-16 throughout,
  without binary controls or an armoured-data header. A non-text item retains its filename,
  with the reason; of larger candidates only the first 4 KiB are looked at, once, to tell a
  mailbox (below, "Mails in a mailbox"), which is read as one at any size. Explicit names such as
  README keep their original decoder and bounds. An attachment's existing MIME route is
  never displaced by this filename guess.
- PDFs list reached physical pages with fewer than 10 index words in `to_recognize`,
  after header/footer removal. Counting uses `tokenize`; titles, forms and outlines are outside
  the page text. Blank and scanned pages are included, including when the result has no text.
  A page where a reader bound skipped content is listed when what was read of it holds fewer
  than 10 words (recognition can recover the rest; the cut outcome stays); pages never reached
  are excluded. In a top-level PDF a page with some words, at least 14 right-to-left letters and
  fewer others is not listed, whatever its word count. Pages keep their physical numbers. Page text is counted before output character cuts. The helper writes this list
  as the record's `to-recognize` part, one ascending page number per LF-terminated line.
- Evidence (record README, "The evidence part"): a top-level PDF reading names its reached pages
  without an index word, and top-level Word, Excel, OpenDocument spreadsheet and PowerPoint readings name the text that the
  file itself hides in its default view. Their makers end with the part's version (`docx
  <v>-r<closure>-e5`, `pptx <v>-r<closure>-e5`). Excel's adds the revision of its sheet claims
  (`-e5.1`, `jsr_office::xlsx::REVISION`) and the PDF's that of its reading (`pdf 4-e5.7`,
  `jsr_pdf::REVISION`, whose comment lists what each one changed). Embedded readings keep no
  evidence.
- A revision of the PDF reading may change text, so a PDF's embedded identity (`Kind::embedded`)
  names it too (`pdf 4.7`). The makers of containers and Office hosts name a hash over all
  embedded identities (`-r7a0be622`, pinned in `tests/versions.rs` with its history). A changed
  identity reads every file of the 13 container and Office host kinds once more (mail, mbox, zip,
  msg; doc, xls, ppt, docx, xlsx, pptx, odt, ods, odp), whether or not it holds such a file:
  their records do not say which kinds they read inside.
- A PDF reading whose text is white space alone is `full`, not `no-text`, when a page's
  replacement text is that text. Any other white space alone (a blank PDF, a white-space title,
  a text file of spaces) stays `no-text`.
- Plain text: UTF-8 (with or without BOM), UTF-16 LE/BE with BOM; otherwise Windows-1252. NUL
  bytes in the first 8 KiB make it binary: a failure, not text.
- Excel measurements: a numeric cell formatted as a fraction (for example, `# ?/?`) can be
  indexed as its stored decimal. Both `0.375` and `0.3748` can display as `3/8`, so an exact
  search for `"0.375"` can miss the sheet you remember. Try a row label and check the measurement
  in the original workbook. A cell containing the text `3/8` keeps those characters.
- Structured CSV/TSV (`.csv`, `.tsv`, `text/csv`, `text/tab-separated-values`; `csv 2`, `tsv 1`):
  streaming RFC-4180 parser emitting one line per logical row with tab-joined cells (folding
  in-cell `\r`/`\n`/`\t` to spaces), preserving duplicate headers and headerless row 1 verbatim,
  emitting a `Heading(2)` mark on line 1, reporting malformed quoting via warnings, refusing
  binary NUL inputs, and bounding logical rows at 1 MiB (`csv-record-bytes`/`tsv-record-bytes`).
  For CSV only, a separate first line `sep=;` can declare semicolons. The next complete
  row must fit within 4 KiB and contain at least two fully quoted fields separated by
  semicolons. Then the declaration is omitted and all rows follow the usual quoting rules
  with that separator. Unmarked, uncertain, and ordinary comma CSV keep the previous reading.
- JSON (`.json`, `.jsonl`, `.ndjson`, `application/json`, `application/jsonl`,
  `application/x-ndjson`; `json 2`): plain text with the escapes inside its quoted strings read, line by line. `\uXXXX`
  (with surrogate pairs), `\"`, `\\` and `\/` become their characters. `\n`, `\t` and other
  control characters become spaces, so that words stay apart and a JSON line stays one line.
  Nothing is parsed, so damaged, deep and long files are read like any text.
  An explicit MIME `charset=` is decoded first, as for CSV and TSV.
  In mail the 8 KiB looked at for NUL bytes are those after that decoding, as for a text
  attachment.
- Databases (`.sqlite`, `.sqlite3`, `.db`) are not read. They are found by name. A reader for
  them existed from 2026-12-06 to 2026-12-15 (`sqlite 1`, last in a648e84c).
- Limits (default values are guesses): files over 100 MiB are refused before reading; output over 10,485,760 characters is cut
  and marked `truncated`; 60 s per file (`Limits::time`): a timed reading fails with "time limit reached",
  a circumstance that is never kept as a content record. The readers check the time at fixed
  points (PDF: each object loaded, each stream decoded, every 65,536 content operators, the
  repair scan; .docx: unpacking each 64 KiB, every 4,096 XML events); it is not preemptive.
- A panic inside a reader is caught here, once per file, and returned as `Failure` with reason
  "panic"; it is a defect to report, not a normal outcome.

Reader versions are owned by the reader (`VERSION` in its source; plain text's is in
`extract/src/plain.rs`). The default maker is the name, a space and that version. Raise it
whenever text, outcome, marks or fields can change. The recorded probes in
`extract/tests/readings/` bind these outputs to their maker. Record only named expected changes; never bulk-refresh
readings to hide differences. An unchanged maker with changed readings fails with a
version-not-raised diagnostic.

Feature `planted` enables recognition-list and picture-count faults through `JSR_PLANT` only
for checks; `tools/planted.sh` requires each fault to fail its named recognition regression.

RTF (`.rtf`, case ignored) uses office::rtf and maker `rtf 1`, including the
opened-file/helper path, owned bounds and character-cut precedence. Its literal
version probe covers text, fields and marks.

Mail and ZIP containers use the extension table in `routing.rs`, also used by the engine;
unknown inner extensions fall back to that module's MIME table. Format parsers expose byte
ranges or one decoded entry at a time. Inner readers receive an in-memory cursor, the remaining
character budget and the original deadline. No inner name is opened as a filesystem path.
MIME text is decoded before dispatch; HTML receives Unicode with an explicit UTF-8 decoder.
The Office RTF code-page tables are reused for MIME and ZIP CP437 names.

A subject or inner name is a bare line with a heading mark, never a literal `# ` prefix.
Pieces are joined with one LF only when the preceding text does not already end in LF;
empty pieces add nothing, and inner whitespace is preserved. Only inner heading marks survive,
shifted by UTF-8 byte offsets; inner fields and page/recognition marks are discarded.
Mailbox messages and their mailbox share one container depth. mboxrd unescaping occurs once,
before transfer decoding. EML also accepts a Unix envelope when valid headers follow it;
a headerless body beginning with From is retained. MIME alternatives select one subtree; related roots retain named,
nonpicture attachments; signed bodies omit signatures and encrypted bodies warn without text.

### Mails in a mailbox

Top-level mail and mbox are version 12. Each message of a top-level .eml or .mbox writes,
after its subject heading, one line `From: Name <address> · YYYY-MM-DD` (the day as the
sender wrote it in `Date`, zone ignored; `Date: YYYY-MM-DD` without a sender; no line
without either). Embedded mails keep their reading and identity (`mail 10`, `mbox 10`).
A top-level mbox reading adds `field-messages`: one LF-terminated line per message
that gave text, eight fields separated by spaces: start and end of the message in the
text (half-open UTF-8 byte offsets, ascending, not overlapping), start and end of its
subject, start and end of the sender in its `From:` line (empty ranges when absent),
its one-based position in the mailbox, its day or `-`, and three numbers for its body
words as the index stores them: the first word position, the position after its last word
and its word count (positions as `jsr_tokenize::for_each_spanned_between` gives them with
the message starts and the last end as breaks). Recognised attachment text is appended
after the last message. The engine leaves a word position unused at every message start
and after the last end, so no phrase spans two mails (crates/engine, `messages.rs`), names
the mail of each cited line, and ranks a mailbox by its best mail.

A top-level mailbox whose file is larger than the text bound is read from its newest mail
back (mbox version 13): each mail's text is first measured in a reading of its own, from the
last mail towards the first, until the next would pass the bound; reading then starts at the
first mail that fits, so the newest mails are whole and the oldest left out. The outcome is
`cut chars`, mails keep their positions in the mailbox (the map's seventh field, attachment
labels), and attachment pages keep their hashes, so recognition is reused when mails are
added. The newest mail is read even when it alone passes the bound. Such a reading stores the part
`field-mails-kept` with `newest`; only then does the engine call the kept mails the newest.
When the measuring takes more than a third of the time left, the mails are read in file
order as before, without that part. The measuring reads the
kept mails twice; a mailbox whose file is within the bound is read once, as before.

A mailbox read on its own (mbox version 15) is read from its file, never held whole: one pass
finds where each mail lies (split exactly as a mailbox held in memory), the day of its `Date`
and its first `X-Mozilla-Status`; then the mails are read one at a time. Mails Thunderbird
marked deleted (flag 0x0008), which stay in the file until the folder is compacted, are left
out; the others keep their positions. Such a mailbox may be up to 4 GiB
(`routing::MAILBOX_BYTES`, Thunderbird's own folder limit) whatever the file bound; a single
mail larger than the file bound is left out (`cut file-bytes`). A mailbox inside an archive
or a mail is read as before, from memory and with every mail. A file without an extension
whose first 4 KiB begin with `From ` and hold at least two mail header lines
(`routing::mailbox_head`), as Thunderbird keeps each folder ("Inbox", "Sent"), is a mailbox.
`MailFile` gives one mail of a mailbox by its position with the bytes it was sent with (the
mailbox's own separator line and quoting taken away), for the folder a person saves of a Space.

### Scans in saved mail and ZIP

Top-level mail, mailbox, MSG and ZIP readings also list eligible attachment pages.
The ordinary traversal still controls MIME selection, attachment decoding, ZIP checks,
depth and expansion. Picture transfer decoding in mail and by-value picture
streams in MSG have their own shared 1 GiB allowance per original. MSG uses a
separate compound view for these streams so they cannot exhaust the sector
walk for subsequent native attachments. Headers, entry counts, ZIP inflation
and names cost exactly what they did before picture discovery. A built-in
container helper that dies, times out or runs out of memory gets one fallback
with the same limits and scan discovery disabled (a zero-page cut).
An attached PDF contributes the same sparse pages it would list
on its own. Picture headers must describe at least 256 pixels on the shorter side
and 512 on the longer side, including each TIFF page separately. This skips icons
and narrow banners. The first 256 eligible pages form the list. A further page
causes a reported `scan-pages` cut, keeping the metadata below the helper limit.

`to-recognize` numbers those pages consecutively from one. In the same order each
LF-terminated `field-attachments` line contains the lowercase hex SHA-256 of the
decoded attachment, `pdf` or `picture`, one-based physical page and display label,
separated by spaces. Repeated labels gain a number from the second attachment
onwards, once per attachment even for a multipage scan. Unreadable picture
headers warn and mark the reading incomplete. A listed JPEG missing its end
marker also warns and marks the reading incomplete, keeping its page for OCR.
The label can contain spaces. Only the contained drawing
helper reopens this list from a confirmed byte snapshot. It compares the digest
of the complete list before using an ordinal. It can keep up to 8 MiB of encoded
attachments together or a single larger attachment within the ordinary limits.

The new top-level versions are mail and mbox 11, msg 7 and zip 10. Embedded
readings do not return scan lists and keep the earlier identities. This limits
the refresh to the four container readers.

The nine Office host makers and the four container makers append `-r` and the first eight hex digits
of SHA-256 over sorted LF-joined reachable base makers (no final LF). The closure in `containers/mod.rs`
uses every kind in the routing table. Code and plain text use the same decoder but have
distinct identities. The route snapshot covers extensions, whole names and MIME types. Recorded route snapshots,
literal probes and planted guard faults cover this identity.
Raise all affected container base versions when routing or parsing changes.

Fixed record bounds use the outer reader's prefix: depth 8, entries 10,000 (including directories,
failures and duplicates), MIME parts 10,000, headers 1 MiB, expanded bytes 1 GiB and mailbox
messages 1,000,000 and heading marks 100,000. Mailbox MIME parts reset per message; other records share one parts counter.
Inner-reader cuts become `<outer>-inner`, with the original bound retained in warnings. Program
cuts take precedence: chars, then file-bytes, then own bounds. Raising a program bound therefore
retries a record even if another reader bound was also reached. ZIP output is admitted only
after complete inflation, declared-size equality and CRC validation. Warnings retain twenty
examples per kind plus a count; names/fields retain at most 512 sanitized characters.

Office objects use the same reader dispatch with one level per object. OLE
storages are recognised by their streams, OOXML parts by payload content, and
Word altChunks by declared content type. A packaged Ole10Native file can use
its name's extension as a fallback. Embedded text is inserted at its first live
anchor without a name line. Embedded headings keep byte-offset marks, and the
host owns the record's fields and page marks.

The record shares 10,000 object attempts and 1 GiB of bytes produced by Office
embedded reads and metafile inflation. Reached bounds use the outermost reader
prefix and the suffixes `embed-depth`, `embeds` and `embed-bytes`. The record also
shares the program's character, file-byte and time limits with inner readers.

Outlook `.msg` reads the subject, one plain, HTML or compressed RTF body, and attachments
ordered by storage ID. The sender is an author field. Attachment payloads stay in memory;
attached messages and OLE objects share the enclosing container's depth, entry and expansion
limits. Each MAPI property stream allows 100,000 entries. The reading omits sender, recipient
and date headers from the text. It leaves out `.pst` and `.ost` stores, IRM, S/MIME, attachment
references, and appointment, contact and task properties beyond the subject and body.

Word `.doc` and `.dot` also accept RTF, HTML, OOXML Word and PDF payloads. Excel `.xls` and
`.xlt` also accept HTML and OOXML spreadsheets. The record uses the extension's maker.
Scanned PDFs under Word extensions are excluded from text recognition. Word 6/95 and
Excel 5/95 payloads under incompatible extensions are outside this fallback.

### Source locations

Top-level ZIP makers append `-l1`. XLSX, XLS and ODS append `-l2` for maps
checked against sheet declarations including empty sheets, and against
cell declarations before overwritten values disappear. The optional
`field-locations` contains ASCII decimal records separated by LF. Each
starts with two half-open byte ranges in the same record's UTF-8 text,
first the name, then the content. Spreadsheet rows add the one-based row
and column of a cell. ZIP rows add the one-based central directory entry
and follow their children. ZIP names are display headings. Use the entry
number at each level to distinguish names. Embedded readings retain
their existing identities. A refresh can reuse the old text records while
new readers supply locations under distinct keys.

## The day and town of a photo

A picture read as a file of its own keeps what its camera noted (EXIF, in JPEG, PNG, WebP, HEIC and
TIFF) in the part `field-photo`, one LF-terminated line each, either or both:

- `taken 2023-10-14T12:33`: the moment of exposure (DateTimeOriginal) by the camera's clock. The
  dates editors and scanners write are not used, nor the midnight at which an unset clock starts
  a year, nor a year before 1990.
- `near 2267057 3`: the GeoNames number of the nearest settlement (crates/places) and its
  distance in whole kilometres, up to 60. **The position itself is never kept**, neither here nor
  in a log. A receiver without a fix (`V`) and exactly 0, 0 are no position.

The searchable text is unchanged: the search reads these lines (crates/api/src/photos.rs).
Pictures inside mails, archives and Office files keep neither.
