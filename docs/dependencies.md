# Dependencies

All Rust registry dependencies are vendored in `vendor/` for offline builds.
[jsr-ocr](../programs/jsr-ocr/README.md), [jsr-embed](../programs/jsr-embed/README.md) and the
[shared model runtime](../programs/model-runtime/README.md) describe their dependencies.
ONNX Runtime is the current choice (maintainer, 2026-11-16). The model load and run-array
interface is the boundary for switching runtimes. `tools/check.sh` checks the workspace and
both standalone programs on Linux and compiles them for Windows. `tools/rules.sh` enforces
the runtime boundary and the lower transport layer.

- `ed25519-dalek` (`update`): checks that the maintainer signed a release's list before anything of it is
  downloaded or installed. Neither the standard library nor what was here can check a signature. Brings
  `curve25519-dalek`, `subtle`, `signature` and `zeroize`; `pkcs8`, `der`, `spki` and `rand_core` are vendored
  only because Cargo wants every optional part present, and are not built.
- Optional desktop only: `tao` for the native window and event loop, `wry` for the local
  WebKitGTK or WebView2 surface, `gtk` and `rfd` for native folder dialogs on
  Linux and Windows respectively. These keep native
  calls in `sys` and avoid raw graphics and COM bindings here. `base64` carries bounded PNG
  previews as data, not file links. `dirs` finds the person's Documents, Desktop, Downloads and home
  folders. `webkit2gtk` (Linux) and `webview2-com` (Windows) report when the window's page has
  stopped or no longer answers. `windows` opens a found file or shows its folder through Windows' own
  launcher, and tells which languages the person wants programs in; in `confine` it calls the media parts of Windows that play a video or recording. `windows-core`,
  which it brings along, is named itself for the open file that those parts read. Apart from these two on Windows, none is needed by the ordinary command-line build.
- `nix` (Linux): atomically exchange a staged assistant settings file and the exact displaced file, so an unrelated edit is never blindly deleted; the process feature also lets drawing helpers request termination when their parent thread exits, and `sys` hands a photo to a sealed-off system program as a file in memory only. Already-vendored `getrandom` supplies independent per-connection generations so reconnecting does not renew access for a previous session. `toml_edit` (already used in the build) edits the selected Codex section without rewriting other settings or comments.
- `windows-sys` (Windows built-in readers) provides the AppContainer, job and process creation calls missing from the standard library. Already vendored.
- `seccompiler` (Linux built-in readers): install a kernel system-call allowlist after acquiring the input and watchdog, without privileges, a second program or unsafe workspace code. `libc` supplies target-specific constant numbers only; it was already vendored. Source: Rust-VMM, Apache-2.0 OR BSD-3-Clause, default features off.
- `unicode-normalization`: NFKC for words (ligatures, full-width forms from PDFs); hard to get
  right, small.
- `quick-xml`, `zip` (inflating only, through the already vendored `flate2`): Office OOXML is zip + XML.
  `zip` always brings `typed-path` for the names inside, and `constant_time_eq`, `getrandom` and `zeroize` for
  passwords, which nothing here uses. AES, the other methods and the date features stay off.
- `flate2`, `crc32fast`: bounded ZIP-container inflation and entry CRC validation (already vendored).
- `miniz_oxide` (deflate), `aes`, `md-5`, `sha2`: PDF filters and encryption;
  `sha2` also checksums the lasting record form and store files, and fingerprints container reader closures.
- `cap`: the helper role's counting memory allocator, with its limit set before reading.
- `fs2`: `sys` uses its safe disk-space query on the volume containing the models directory.
  Model fetches use this value to keep 512 MiB free for the next index update. The standard
  library and the existing dependencies lack this query on Linux and Windows. The vendored
  crate adds one package and uses the already vendored `libc` and `winapi`.
- `hayro`: pure Rust PDF page drawing, including its CCITT, JBIG2 and JPEG 2000 decoders;
  defaults embed the standard PDF fonts and CMaps so drawing needs no installed fonts or files.
  Its rasterizer, colour, font and compression dependencies are vendored with it. Only `render`
  uses it; `jsr` links it for the drawing helper, while the text reader does not call it. It must run inside a bounded helper:
  its intermediate allocations and processing time are not bounded by the output pixel ceiling.
- Local hayro patches (`vendor/hayro-0.9.0/src/lib.rs`, `src/image.rs`): render MediaBox,
  fit axis-aligned images to integer device bounds, align their interpolation grid, and use
  integer source spans for reductions smaller than 2:1. These fix measured differences from
  Poppler on scans. Regression PDFs
  in `render` cover origin, crop, rotation, sampling and reduction.
- Local hayro patch (`vendor/hayro-interpret-0.9.0/src/interpret/mod.rs`): `Q` inside a text
  object keeps the text and text line matrices, which are not part of the graphics state, for
  a `Q` whose `q` is in the same content stream. Files converted to dark colours wrap every
  piece of text in `q` and `Q`; their text was drawn over itself. `render/tests/text_place.rs`
  covers it.
- Local allocation guards in `hayro-syntax` (`object/stream.rs`, `filter/{ccitt,dct,jbig2,jpx,lzw_flate}.rs`)
  check addressable image layouts before filtering, native codec dimensions before pixel decoding,
  and predictor row arithmetic before scratch allocation; CCITT buffers allocate fallibly.
  `hayro-interpret/src/x_object/decode/mod.rs` rechecks decoded dimensions before conversion.
  `tiff/src/decoder/image.rs` checks tiles against its existing intermediate-buffer limit and
  JPEG strip dimensions against the enclosing chunk before JPEG pixel allocation. These patches
  have public byte-API regressions in `render/tests/hostile_images.rs` and
  `pictures/tests/hostile_chunks.rs`. Vendor checksums track the confined source changes.
- `image-webp`: decodes still WebP pictures in `pictures`.
- `hayro-ccitt` also decodes TIFF Group 3 strips in `pictures`: `tiff`'s fax feature implements
  only Group 4. The same already-vendored pure Rust decoder handles both 1D and 2D Group 3,
  with strip, row, bit-order and output-area checks before decoding.
- `png`, `zune-jpeg`, `zune-core`, `tiff`: signature-based picture decoding with header inspection
  before pixel allocation. TIFF's defaults include Deflate, LZW, JPEG and CCITT fax compression,
  multipage TIFF and BigTIFF. PNG expansion handles palettes and low-bit samples. No external
  tools or native codecs are used; JPEG's raw EXIF and TIFF tags supply the orientation.
- `symphonia`, `symphonia-opus` (sound in `listen`): decode MP3, AAC, ALAC, Vorbis, Opus, FLAC, AIFF and coded WAV
  without a program of the system, so recordings are heard on Windows and on any Linux. Pure Rust, linked by `jsr`, run
  only in the bounded helper on a stranger's file. Off are Matroska and CAF, and `opt-simd`, which would bring `rustfft`
  and its `unsafe` code for a gain nobody notices beside the speech model. They bring `extended`, `lazy_static`,
  `num-complex` and `regex-lite`. Licence MPL-2.0: the vendored sources are unchanged and `packaging/notices.py` names where they are.
- `serde`, `serde_json`: read B8's bounded tokenizer JSON into typed tables in `embed`.
- No direct workspace dependency on ICU or `memmap2`. File locking uses the standard
  library.

How the number of libraries grew when pictures and page drawing were added (November 2026):
before either was linked, `jsr` had 40 compiled libraries (10 workspace + 30 external). Their separate normal graphs contain 76 external libraries for `render`
and 24 for `pictures`; 74 new registry packages are vendored, including other-target packages.
In that step, product/test/tool lines changed from 18,370/14,792/2,493 to 19,222/14,986/2,493.
Connecting the picture reader raised `jsr`'s normal host graph to 58 libraries:
12 workspace and 46 external (13 declared and 33 brought in); no new packages are vendored.
Linking drawing into the helper raised it to 113 libraries: 13 workspace and 100
external (counted as the distinct packages of `cargo tree -p jsr -e normal` on the host; main had 40).
The [measurement summary](../crates/render/measurements/README.md) names the historical evidence
and the two colour differences accepted then. OHR-Bench coverage remains
unverified. Drawing uses a separate bounded helper route in engine; recognition follows the reader
commit when models and a runtime are supplied, publishing complete compositions in bounded portions.

The local TIFF palette patch exposes 1/2/4/8-bit packed indices without colour conversion;
`pictures` validates ColorMap and converts to grey. `pictures` also scales 16-bit grey, handles
CMYK/grey-alpha/float TIFFs, and decodes malformed JPEG EXIF unturned with a note.

The engine checker and the shipped application both use `serde_json` (1.0.157).
The application reads configuration, model metadata and bounded assistant messages, not
just test data. The separate OCR and embedding programs pin the same release; `zmij`
supplies its number formatting. All sources and licenses are supplied offline.
