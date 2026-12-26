# office (jsr-office)

Reads Word, spreadsheet and presentation OOXML packages (ECMA-376).
Extract supplies an in-memory dispatch for embedded objects through the Office readers.

`rtf::read` (`rtf 1`) reads bytes beginning, after ASCII whitespace, with
`{\rtf`. It emits a trimmed title, headers, body, footers, mixed citation-order
notes, then annotations. Paragraphs/stories use one LF without a final LF;
tables use tabs, with spaces between cell paragraphs. Outline levels and heading
styles produce UTF-8 byte-offset marks. Title and author are capped at 512
characters; only the title joins the searchable text. Field/object stored results
and shape text are read, while instructions, links, pictures, embedded bytes,
hidden/deleted text and unknown optional destinations are skipped. Encapsulated
mail HTML remains ordinary RTF; HTML tag destinations are omitted.

RTF input uses the caller's file-byte limit. Group depth is 1,000 (`rtf-depth`),
fonts and styles each 10,000 (`rtf-declarations`), stories 100,000 (`rtf-stories`),
and headings 100,000 (`rtf-marks`). Crossing a bound stops parsing and retains
prior text. Control words over 32 letters or parameters over 10 digits warn and
are ignored. Damage recovers with warnings; after 20 of a kind the remainder is
counted. Single-byte tables are generated from Python's standard-library codecs
by `tools/rtf_codepages.py`: Windows 874 and 1250–1258, Mac Roman, DOS 437/850.
Unsupported pages preserve ASCII and Unicode escapes and replace high bytes,
with one warning per page. Buffered order classes retain at most chars+1 each;
final assembly applies one character budget across all stories. Metadata has
its separate cap. No link, object or field causes another resource to be opened.

`odt::read`, `ods::read` and `odp::read` (base makers `odt 2`, `ods 2`, `odp 2`)
serve ODT/OTT/FODT, ODS/OTS/FODS and ODP/OTP/FODP, including templates and flat
XML. Package declarations, flat root declarations, manifest declarations and body
kind must agree. ZIP names compare exactly; duplicate entries use the first and warn.
ODF permits trailing ZIP bytes; EPUB retains its existing strict directory-end check.
Main package parts are content.xml, styles.xml, meta.xml, the manifest and the
mimetype. Encryption of a main part refuses the document before text output. Optional styles/metadata damage
warns; their own bounds preserve body text. DTDs, external entities, links and embedded
objects cause no filesystem or network access. Metadata title and preferred initial
creator are capped to 512 characters; a trimmed nonblank title leads the text.

Text paragraphs and headings follow ODF whitespace rules, explicit spaces/tabs/breaks,
with inline span/link text kept adjacent. Headers precede the body, footers follow,
then citation-order notes and annotations. Tables use tabs between cells and spaces
between cell paragraphs. Generated index bodies and ruby bases are read; templates,
tracked deletions and ruby readings are omitted. Spreadsheet sheet names are headings;
nonempty rows/cells expand repetitions only within 16,384 columns and 1,048,576 rows.
Paragraphs override cached values; remaining numeric values use the existing General
formatter, without evaluating formulas. Sheet annotations/drawings follow cells, and
literal master headers/footers follow sheets without placeholder fields. Presentation
pages, including hidden/empty pages, retain page marks; title shapes have heading marks,
then notes-frame text and annotations. Masters/layouts are omitted.

ODF uses the package limits below plus a bounded XML arena (500,000 nodes, nesting
256 or the supplied smaller depth) and 20,000 presentation pages. Each own bound is
carried as `<reader>-xml-nodes`, `<reader>-xml-depth`, `odp-pages`, `ods-columns` or
`ods-rows`, in addition to package bounds. Earlier text survives; character cuts also
carry `chars`. Flat files use one XML document, so malformed optional material fails
that main document. Output and UTF-8 marks agree directly, through helpers and stores.
A spreadsheet read on its own (`EmbeddedReader::top`) reads each sheet row as it closes:
a row whose cells hold no comment, drawing, object, note or heading is kept as its line,
not as nodes, so large sheets are not cut at the node bound; rows after lines certainly
filling the character bound are not kept. Its readings equal the whole-tree reading.
It also leaves out a master header/footer made only of fields and their labels ("Page").

`html::read` (`html 2`) serves HTML/HTM/XHTML by the same byte-based mode selection.
It emits the first title, then body text in source order, without a final newline.
Block boundaries and br coalesce; table rows use tabs between cells, and cell
blocks become spaces. Inline tags add no spacing; ASCII whitespace collapses.
Preformatted text preserves whitespace after newline normalization and its first-LF
rule. Headings carry byte offsets after decoding, including across multibyte text
and character cuts. Scripts, styles, templates and non-title head content are ignored.
HTML tokenization is based on the WHATWG tokenizer's data, tag/attribute, comment,
raw-text, RCDATA and reference states; it deliberately does not build a browser tree.
The [complete named-reference data](data/README.md) comes from the standard.

`html::choose_charset` chooses BOM, then a declaration in the first 1024 bytes,
then valid UTF-8 or windows-1252. `html::read_bytes(bytes, charset, limits)` lets a
caller supply a charset separately. UTF-8, UTF-16LE/BE and windows-1252 are supported;
ISO-8859-1, latin1 and us-ascii labels map to windows-1252. Malformed declared bytes
are replaced with a warning. A page that is a file of its own (`html::read_alone`,
`html 2-c1`) also knows the older sets that mails and text files are read in; their
names and tables are in `charsets` alone. Pages inside archives and e-books do not, so
none of those is read again. A page that declares an older set but is valid UTF-8 with
characters beyond ASCII is read as UTF-8: it was saved anew under its old name. A set
nobody here knows stays a named failure.
An XML declaration selects complete XML parsing, with CDATA, self-closing tags and
XHTML namespaces. Malformed XML restarts once as HTML, including with a zero text
budget. DTDs and their internal/external entity declarations are never expanded.
Unknown XML references remain literal and warn.

`epub::read` (`epub 2`) serves EPUB 2/3. It reads the first package-type container
rootfile, package title/creator and the spine in order, including non-linear items.
Chapter titles are excluded. Repeated idrefs warn and read once; unsupported items
follow bounded, cycle-checked manifest fallbacks to XHTML. Unavailable chapters
warn and are skipped; a book with no available chapter fails. Textless chapters
are available. Encryption metadata is checked for every selected content path
before emitting any text, even with a zero character budget. Unused encrypted
resources, including obfuscated fonts, require no reads.

EPUB uses the existing bounded ZIP loader with exact names; Office's case-folded
names are unchanged. Hrefs are percent-decoded before containment validation.
Only archive bytes are read; no resource, entity, URI or filesystem link is opened.
Duplicate ZIP names use the first central-directory entry and warn. The adapter
reverses central-directory records before using zip 2's last-name-wins map; local
headers, payloads, CRC validation and the bounded unpacker stay unchanged.

`invoice::read` serves electronic invoices (XRechnung and other EN 16931 invoices) in
both syntaxes: a UBL `Invoice` or `CreditNote` root and a CII `CrossIndustryInvoice`
root, each in its namespace. The root decides, never the file name; any other XML,
and an invoice that fails to parse or passes the bounds (500,000 elements, the
nesting limit, the deadline), stays plain text. The reading names the invoice and
its seller as title, then labels in German, in order: number, type, seller, buyer,
dates, amount due, positions (quantity × price = amount, VAT), allowances and
charges, sums, VAT breakdown, payment, references and notes. Amounts and quantities
read the German way (`1.734,43 EUR`), dates as `15.01.2024`. Every value and
attribute not shown under a label follows under "Weitere Angaben" with its element
path; an embedded attachment shows its name, type and size, not its encoded bytes.
The extractor calls it only for a text file read on its own (`text 4`); embedded
text keeps `text 2`. The XML inside a Factur-X/ZUGFeRD PDF is not read.

Web bounds: HTML input 16 MiB; token/attribute bytes 1 MiB; attributes per tag 4096;
tokens per document 500000; nonempty heading marks 20000; nesting 10000. EPUB also
uses the package limits below. Names are `html-` or `epub-`, including shared HTML
bounds inside books. A single text budget covers title and chapters; earlier text
survives later own bounds. Warnings retain twenty examples per kind, then one line
with the remaining and total counts. Web helper cuts explicitly carry `chars`,
which the engine accepts only when it equals the dispatched character budget.

For Excel and PowerPoint packages, a nonblank core title leads the searchable
text on its own line before sheet headings and slide marks. The title still has
its own metadata field. It counts against the character limit. A title alone
cannot make a wordless or refused body a complete reading.

`xlsx::read` (base maker `xlsx 3`) serves xlsx/xlsm/xltx/xltm. Sheets follow the workbook list,
including hidden content. Each sheet name is a heading; actual rows and valued cells
are sorted, with tabs between cells and one line per row. Empty ranges are never expanded.
Shared and inline strings omit phonetics and decode OOXML escapes. Formula cells use
only caches. Number formats use a fixed English locale; [FORMAT.md](FORMAT.md) is the
pre-build literal contract table, exercised by unit tests and the independent interface checks.
After cells come comments, headers/footers without codes, and drawing text.
Rows and drawing paragraphs retain their final line terminator, including at an exact
character cap; wholly textless drawing output is empty.

`pptx::read` (base maker `pptx 3`) serves pptx/pptm/potx/ppsx/potm/ppsm. Slides follow the
presentation list, including hidden and empty slides. Page marks give list positions,
titles have heading marks in drawing order, and groups and tables retain their order.
Notes (except slide-number placeholders) and comments remain in their slide spans.
Markup compatibility chooses the first supported alternative or the fallback once.
Charts shown by a sheet or slide contribute their title, axis titles, series names,
category string caches and formatted number caches, after drawing text and in drawing order.
Chart formulas, chart data workbooks, layouts, masters and external links are omitted.

OpenDocument spreadsheet evidence keeps the entire stored cell text. A saved column or row must
explicitly say `visibility="collapse"`; ambiguous repeats or partly hidden merged cells are not
treated as proof. A sheet claim needs a unique direct table style with `display="false"`, another
explicitly shown sheet, and no uncertain saved tab selection. The first sheet is never hidden on
the reader's word. Up to 262,144 nonjoining byte ranges are collected. Unknown styles, selected
views, filtering, unproved width/height and inserted embedded content can leave a claim out. No warning does not prove a value is visible.

Hidden in the default view (`hidden` lines of the evidence part, crates/record/README.md).
The Word, Excel, OpenDocument spreadsheet and PowerPoint readers serve the text they always served and report, for byte
ranges of it, that the file itself hides them in its default view, and why; text they cannot
judge from the file alone carries no token and is kept. Word: `vanish` resolved from
`docDefaults` through the paragraph style chain (or the default paragraph style) and the
character style chain to the run, an explicit `w:val="0"` switching it off and a paragraph and
character style both setting it cancelling (a toggle); `tiny` where `w:sz` is under 2
half-points and, for complex-script or East Asian text or a `w:cs` run, `w:szCs` too;
`same-colour` only for an explicit `w:color` `FFFFFF` (never `auto` or a theme colour) with no
run or paragraph shading, highlight or text effect, outside tables, text boxes, drawings and VML
shapes, in a document without a page background. Word comments are kept (Print Layout shows
them). A paragraph's heading sign `# ` is hidden with its wholly hidden heading. Excel:
`hidden-sheet` (state `hidden` or `veryHidden`, except the sheet LibreOffice Calc opens and shows
whatever its state: the sheet at the first workbook view's `activeTab` when that is plain digits
below the number of sheet entries, counting entries not read, and the first sheet when
`activeTab` or the views are absent; no sheet is claimed where `activeTab` is anything else, where
there is more than one workbook view, or where workbook.xml could be read otherwise: `sheets`,
`sheet`, `bookViews` or `workbookView` other than the root's lists and their entries in the
SpreadsheetML namespace (so also inside a markup compatibility alternative; one holding none of
them, as Excel's saved path, changes nothing), more than one list, or a prefixed `activeTab`; the top-level maker names this revision, `-e5.1`), `hidden-row` and `hidden-column` (`hidden`, or
`customHeight`/`customWidth` with an explicit 0; a merged cell's value only where its whole
area is hidden; a hidden value goes with the tab before it), `not-in-view` for cell and
threaded comments and headers and footers. A number format whose section for the value is
empty already serves empty text. Excel makes no
`same-colour` claim (a named limit): the colour a cell shows depends on number formats such as
`[Red]0`, conditional formats, rich-text runs, themes and style defaults, which the reader does
not model, so text coloured like its cell is kept. PowerPoint:
`hidden-slide` (`show="0"`), `hidden-shape` (`cNvPr hidden="1"` on a shape, or on a group with
all it holds), `off-slide` (a frame of its own, unturned, not a placeholder, in no turned group,
wrapped horizontal text, wholly left or right of the slide, below it with top-anchored text or
above it with bottom-anchored text; not where the slide size is missing or under one inch), `not-in-view` for speaker notes and comments. Shapes covered
by later shapes, slide master text, conditional formats, table styles and text in pictures are
not assessed.

Both readers share the Word package loader, XML clock and properties reader.
Their bounds use their own reader prefix (`xlsx-` / `pptx-`) and the limits below.
Cell and chart format codes additionally carry `<reader>-format-bytes=4096` or
`<reader>-format-digits=100` when they exceed those bounds, rather than claiming a full
General-format reading of a supported but oversized code.
Damage to optional parts warns and preserves other parts; main-part damage fails.
Real encrypted compound packages report password protection; other nonzip input reports
that it is not a zip package. Core properties are capped to 512 characters per field.

Word behavior follows. Reads the text of a Word .docx file (ECMA-376). Rebuilt from the docx-rs experiment (final commit
e649038), to this workspace's rules.

- In: the file's bytes (any `Read + Seek`) and `Limits`.
- Out: `Document { text, title, author, truncated, bounds, marks, warnings, embedded, hidden }`
  (`hidden`: the hidden ranges above).
  Text order: title, headers, main story, footers, cited notes, comments. The low-level
  `read` entry lists embedded names, types and sizes for existing callers.
- Product bounds: archive entries, per-part and total unpacked bytes, expansion ratio,
  XML depth and output characters. An own bound returns its name/value in `bounds`, retains
  text already written and marks the reading incomplete. The character cap also sets
  `chars_cut`, so the caller can name `cut chars` when both kinds of bound were reached.
- Errors: `Error` (not a zip, no main document, broken main XML, I/O, time limit).
  The separate path convenience entry also rejects its input-size bound as `TooLarge`.

Reader versions are owned by the reader (`VERSION` in its source; plain text's is in
`extract/src/plain.rs`). The default maker is the name, a space and that version. Raise it
whenever text, outcome, marks or fields can change. The recorded probes in
`extract/tests/readings/` bind these outputs to their maker. Record only named expected changes; never bulk-refresh
readings to hide differences. An unchanged maker with changed readings fails with a
version-not-raised diagnostic.

The product uses `read_with`, with the program's file-bytes bound. The 30 MiB input-size
check belongs only to the separate `read_path` convenience entry, which the product does
not use. Product reader bounds are `docx-entries=20000`, `docx-part-bytes=268435456`,
`docx-total-bytes=536870912`, `docx-ratio=100` (above 1 MiB), and
`docx-xml-depth=10000`. Reaching one yields `over` without text or `cut` with text,
carrying that bound. Partial main-story paragraphs already written are retained.

The host readers locate live objects and pass bounded bytes or a view of an
open compound-file storage to extract. ODF subdocuments and charts render
through the same ODF body rules at their frames. Extract supplies shared
limits and dispatches recognised payloads. Metafiles in PowerPoint drawings
use the existing EMF/WMF decoder.

## Files as they look

Beside the readers of text stand those that say how a file looks. They answer the window's
helper with numbers, colours and words, never with markup, and change no reading.

- `slides`: PowerPoint files. `paper`: Word files. `sheet`: xlsx, xls, ods and lists, with
  number forms, conditional looks and the few formulas those need. `form`: whatever is shown
  as a text, also the saved words of any other file.
- `shapes`: what slides, sheets of paper and cells share: outlines, paint, words in boxes,
  pictures, tables, charts and diagrams. `metafile`: drawings kept as orders (EMF, WMF).
- `units`: lengths and colours as files write them, read in one place.

A reader that is given a limit passes it on; whatever ends early says so (`cut`).
In the program `jsr/src/drawing` serves them all with one loop. The window checks every answer
(`letter/*_wire.rs`) before `letter/view/*.js` builds it: `kit`, `words` and `effort` are what
all views share, `view` shows pages, `part` the matching piece, `cover` the small picture.
