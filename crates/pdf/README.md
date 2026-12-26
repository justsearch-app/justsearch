# pdf

Reads the text of a PDF file (ISO 32000), not scanned pages. Rebuilt from the pdf-rs experiment
(final commit 9b3e3ed), to this workspace's rules.

- In: the file's bytes and a time budget.
- Out: `Extracted { text, title, author, pages, page_text, truncated, bounds, marks, warnings, attachments }`. Text is laid out
  per page in reading order (lines, words, paragraphs, rotation, right-to-left), then the app's
  header/footer removal and hyphen joining, as in pdf-rs. Attached files are listed, not read
  (pdf-rs read attached PDFs; agreed scope).
- A line-end hyphen before a lowercase continuation can disappear in the saved words. This
  recovers a wrapped word such as `Ruderverein`, but printed `Ruder-` followed by
  `und Segelverein` can become `Ruderund Segelverein`. If a quoted phrase misses,
  search an intact word such as `Segelverein`, then check the original page before quoting it.
- `page_text` retains each reached physical page's one-based number and paragraphs after
  header/footer removal, including empty pages, before output-character cuts. A page where a
  bound skipped some content is kept with what was read: recognition can recover what the bound
  left out, and the record's cut outcome stays (whether a bound touched a page cannot be told
  page by page, since fonts and other resources are shared between pages). The page stopped at
  the page-text/content bound and pages beyond it, and pages after the deadline, are excluded. This lets `extract` count index
  words without making this reader depend on the tokenizer. Title, form and outline text
  are not page text. Maker `pdf 4` adds this recognition-page information (after `pdf 3`, a speed change); existing text,
  fields, marks, notes and outcomes are unchanged.
- `replaced`: whether replacement text (`ActualText`) is in the stored text, so a file whose
  only text is a replacement of white space is read in full and not empty.
- Replacement text (`/ActualText` of marked content) is logical text: it stands for what is
  drawn inside its span but need not match it in number, order or place. Its value is read
  as a PDF text string; control characters other than tab, carriage return and line feed are
  dropped (stored text is valid UTF-8 without them; a value left empty is an empty
  replacement), the rest is kept as decoded, white space included. A nonempty
  replacement is one opaque segment of the native text: laid out as written, never reversed
  for right-to-left order, never hyphen-joined, never dropped as a duplicate of nearby text,
  its bytes never trimmed. One of white space alone (a tab, a no-break space, a line feed:
  word processors write tabs and fixed spaces so) is kept but takes no part in the layout: it
  is written where it falls in the content, in place of the space that would separate the
  text before it from the text after it, starts no line or paragraph, and the next glyph is
  placed against the last drawn one, so the ordinary text keeps its lines; a file whose page
  text is such replacements alone is read in full, not empty. A paragraph holding one is cut at each replacement into pieces;
  ordinary pieces are put in reading order line by line and hyphen-joined on their own, so
  no ordering, joining or merging crosses a replacement (a paragraph without one is read as it
  always was). A nonempty replacement is kept also when it wraps no drawn glyph (only
  a painted path, an empty inner replacement, or nothing): the first drawn glyph's place,
  else that of glyphs an empty inner replacement removed, of what was painted in the span,
  or one space after the text before it orders the text; nothing else is taken from it (a
  painted shape counts whole here, also where a clip or a layer that is off hides it, and a
  stroke as reaching anywhere, so the replacement can come a line earlier or later). An
  empty replacement removes what it wraps. Nested spans are one replacement. Header and footer
  removal treats a paragraph holding a replacement like any other: a short paragraph repeated
  first (or last) on at least half the pages goes, a replacement repeated as each page's
  heading included. Since a hidden shape counts like a visible one, this also takes a
  replacement drawn over a clipped shape at the foot of every page. A malformed number in the
  drawing can move a replacement to a paragraph of its own. These are PDF revisions 1 to 6 (`REVISION`; top-level maker
  `pdf 4-e5.7`); a normal update rereads records made under earlier PDF revisions. A PDF inside a container or an Office file is read the
  same way; the makers of containers and Office hosts name the revision
  in their closure (`pdf 4.7`), so their readings are read again on update too.
  Separately painted TeX accents are joined only when their pen positions overlap the following letter. Literal operators, whitespace and ActualText are preserved.
- **Right-to-left lines** (`src/rtl.rs`, revision 12, a top-level reading only). Producers write
  Arabic, Persian and Hebrew in every order: Qt the words from left to right with the letters of
  each from right to left, LibreOffice the other way round, Word whole lines as they stand. So on
  a page with such letters each baseline is read from where its glyphs stand. A mark goes to its
  letter (after it in text written as read, before it in text written as it stands). A space is a
  written one or a gap. Numbers and Latin words keep their order inside. Drawn letter shapes become
  ordinary letters; where two shapes show that neighbouring letters are not joined, a non-joiner is
  put between them; a line that only stretches a word goes. In a line that runs left to right
  only the right-to-left stretches are put in order. Which way a line runs: the letters at its
  ends, its full stop, else what most of the page is.
  Replacement text in such a line is moved to its place in the reading order as one piece, with
  the extent of all that was drawn in it; its characters stay as decoded except such stretching
  lines, dropped in the whole line. In a line running left to right, replacement text standing
  more than a letter height apart still stops the ordering.
  Qt leaves a hamza drawn together with its vowel out of the font's Unicode map: over or under an
  alef it is read as أ or إ from its height, on any other letter such a mark is dropped (it is a
  doubling with its vowel, which changes no letter).
  Known gaps: letters stacked across baselines (Urdu Nastaliq) still come out in pieces; a font
  that names a letter wrongly is believed; a date written with hyphens in Arabic text reads as it
  looks on the page.
- Inside: objects and syntax, cross-reference tables and streams, object streams, repair of broken
  files, standard filters, RC4/AES with the empty user password, simple, Type3 and CID fonts,
  encodings, CMaps (Adobe's data as data), embedded TrueType/CFF tables needed for Unicode.
- Limits: input size, objects resolved, stream bytes decoded, content held per page, nesting of
  forms, output characters, and the time budget; when one is reached the result is `truncated` or
  an error, never a hang.
- Errors: `Error` (not a PDF, encrypted with a real password, too large, out of time).


Every resource bound that skips content marks the reading `truncated` and adds a warning
naming the bound, even when processing continues. The text extraction/layout is unchanged.
The limits below are guesses inherited from the experiment unless otherwise noted; byte
units are exact, MiB = 1,048,576. A per-file time budget is supplied by the caller.

| Resource | Value |
|---|---:|
| input bytes | 104,857,600 (100 MiB); larger input is an error |
| output characters | 10,485,760 (the app's bound) |
| accumulated page text bytes before joining | 41,943,040 |
| decoded bytes per stream / joined page content | 134,217,728 (128 MiB) |
| total decoded stream bytes per file, counting repeated decodes | 2,147,483,648 |
| content held at once, page plus nested forms | 268,435,456 (256 MiB) |
| form calls per file, including attempted XObject calls | 100,000 |
| nested forms | 16 |
| glyphs held per page | 1,000,000 |
| content operators per file | 200,000,000; checked every 65,536 operators |
| content operands | 4,096 |
| saved graphics states / marked content nesting | 256 / 1,024 |
| object array/dictionary nesting depth (root depth 0) | 64; deeper containers are skipped |
| concurrent object loading nesting | 33 |
| indirect reference chain | 16 |
| cross-reference sections | 512 |
| cross-reference entries per section/subsection | 10,000,000 |
| objects in one object stream | 1,000,000 |
| pages in the page-tree walk | 200,001 |
| annotations considered per page (including attachments) | 10,000 |
| outline titles / referenced outline nodes before a direct node | 20,000 / 20,001 |
| form field values / referenced form field nodes | 10,001 / 100,001 |
| direct choice options compared when no saved selection index is present | 20,000 per document; retain the stored value when the caption cannot be established |
| referenced attachment name-tree nodes / attachment specifications | 10,001 / 1,000 |
| CMap parsed entries / pending operands | 2,000,000 / 1,000,000 |
| predefined CMap parent nesting | 4 |
| Type1 encoding bytes inspected | 200,000 |
| TrueType tables inspected | 512 |
| TrueType Unicode groups / code-lookup groups | 1,000,000 / 100,000 |
| TrueType code-lookup range size | 65,536 |
| TrueType post strings | 65,536 |
| predictor colors / bits per component / columns | 32 / 16 / 1,048,576 |
| CID width entries (checked between groups) | 2,000,000 |
| CID width range size | 100,000 (endpoint difference must be below 100,000) |

Format ranges also constrain decoding: CMap codes have 1–4 bytes; LZW codes use at most
12 bits and a 4,096-entry dictionary. Predictor parameters above the table
values mark truncation when clamped. Invalid format ranges do not introduce an additional
content stream cutoff. Cyclic forms and repeated tree nodes are ignored.
Image-only filters, scanned text and attached-file contents are outside the reader's scope.

Feature `planted` enables `pdf-caps-reported-full` through `JSR_PLANT` only for checks;
`tools/planted.sh` requires its named skipped-form regression to fail.

Reader versions are owned by the reader (`VERSION` in its source; plain text's is in
`extract/src/plain.rs`). The default maker is the name, a space and that version. Raise it
whenever text, outcome, marks or fields can change. The recorded probes in
`extract/tests/readings/` bind these outputs to their maker. Record only named expected changes; never bulk-refresh
readings to hide differences. An unchanged maker with changed readings fails with a
version-not-raised diagnostic.

Own bounds are the named caps in `doc`, `content`, `extras` and the output byte/character
caps. Their record names are `pdf-` followed by the cap's words lowercased and joined by hyphens; the
numeric value in parentheses is carried in `bounds`. A skipped nested form keeps the
following page text and reports incompleteness. Page marks are assembled after layout
and header/footer removal without changing the existing text assembly or page numbers.


**Selected form choices.** A directly declared single-choice widget can store an
export value that differs from its human-readable caption. The reader keeps
the stored value on its existing field line. When the saved index agrees with
that value, or exactly one option matches the value with no index supplied, it
may add the paired caption after the original fields and outline. The unnumbered
line repeats the real field name. Unknown or inherited definitions, editable
controls, multiple selections and ambiguous values add no caption. This is
saved form data, not a quotation from a particular printed page.
