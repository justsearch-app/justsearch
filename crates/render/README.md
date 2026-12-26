# render

Draws one PDF page from bytes with hayro, into grey pixels for recognition or colour pixels to look at. Lowest layer: no other workspace
part, file access, saved state, installed fonts, native decoder or external program.
The command-line helper drawing role connects it to the engine through bounded pipes.

The part 5c amendment accepts the two colour pages at their recorded differences. See the
[short sourced figures](measurements/README.md) for those differences, retained limits, memory,
time and library counts. Withheld OHR-Bench coverage remains unverified.

`page_count(&[u8])` returns the number of pages without drawing. `page(bytes, number, Settings)`
uses a **one-based** page number and returns `Pixels { width, height, gray, notes }`: one byte per pixel,
rows top to bottom, white background. Colour uses Pillow's fixed-point ITU-R 601-2 conversion
(0.299 R + 0.587 G + 0.114 B, rounded). MediaBox, its origin and the PDF rotation determine
the canvas, matching `pdftoppm` without `-cropbox`. Embedded images use interpolation. Local
hayro patches align axis-aligned raster bounds/sampling with Poppler and use integer source
spans for reductions smaller than 2:1; other reductions retain hayro's Hermite prefilter.
`Settings::default()` selects 300 dpi and a 50,000,000 pixel ceiling (the scans step's agreement).
When a 300 dpi drawing exceeds the ceiling, it is fitted at the largest whole dpi from 299
down to 150 whose rounded-up width times rounded-up height fits. It uses the same MediaBox,
origin and rotation; if 150 dpi still exceeds the ceiling it stays `over pixels`. A fitted
page has `notes` exactly `dpi <d>`; a 300 dpi page has empty notes and unchanged pixels.
Explicit resolutions other than 300 dpi stay fixed. Drawing maker `render 2` owns this rule;
picture files are unchanged. A fitted page is complete and can be recognized normally.
Both settings are public; zero pixels refuses every positive-area page. Nonfinite or nonpositive
resolutions fail. The area, rounded up to whole dimensions, is checked before constructing any
raster surface. A renderer dimension above 65,535 fails even if its area fits (Vello's u16 range).

Errors are `OverPixels` ("over pixels") or `Failed(reason)` ("failed <reason>"). Reasons are
nonempty words on one line. Invalid/unsupported PDFs, page numbers outside the document and
hayro's reported incomplete content fail. No panic-catching or synthetic replacement pixels.
Hayro supports CCITT, JBIG2, JPEG 2000, JPEG and flate images as well as vector and text drawing;
its default embedded standard fonts and CMaps are enabled. Other missing fonts use hayro's
standard-font substitution. Hayro's supported PDF subset, repair behavior and colour management
are inherited; this is not a promise of pixel identity with Poppler for all PDFs.

Input is at most 100 MiB (the existing readers' ceiling); the part owns this check. Output is
bounded by the caller's pixel setting. The ceiling bounds output pixels, **not intermediate
allocations**: PDF parsing, embedded images, fonts, masks, paths and compression can allocate
before or during drawing. Parsing may also read compressed content for other pages when loading
the page tree. Local decoder guards reject image layouts whose expanded channel buffers cannot
be addressed, before filtering or conversion, and independently check CCITT Columns and codec
header dimensions. Predictor rows use checked arithmetic and must fit the decoded stream before
scratch allocation. CCITT output reservation is fallible, including growth when Rows is unknown.
These guards do not impose a separate embedded-image pixel ceiling.
Use only in the per-file helper with its allocator limit and deadline (part 5c);
time and total memory bounds belong there. A finite hostile corpus cannot establish that upstream
code never panics for all possible byte strings; the helper contains those failures and the caller can start another helper for later pages. No native code is required by this decoding path.

`cargo test --offline -p jsr-render` tests small built PDFs and refusal paths. The thin
`p5a-render` example implements the independent checks' stdin-byte protocol: `count`, or
`page --page N [--dpi DPI] [--max-pixels N]`; it calls these APIs and emits a JSON header then
the raw grey bytes. It does not create files. Per-page Poppler differences and memory/time
measurements belong to the acceptance report, not a hardcoded performance promise.

Fallible page-buffer allocation refusal returns `Error::Memory`, distinct from a
content failure. The bounded drawing helper ends on it; the engine counts a
drawing death, so raising the memory bound can retry it. It never becomes a
permanent `drawn failed` record.
