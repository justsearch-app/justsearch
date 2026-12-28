# pictures

Decodes JPEG, PNG, TIFF, WebP and PGM/PPM bytes by signature, without a file name, and recognises the outer form of HEIC. Second layer, using no other
workspace part, filesystem access, saved state, native codec or external process. The picture
reader in `extract` uses `page_count` in the bounded helper; pixels are decoded only in the
command-line drawing helper; the engine never decodes.

The [part 5a measurements](../render/measurements/README.md) record the passing picture/bounds
checks, the before/after 16-bit grey regression, memory at the ceiling and dependency counts.
The two PDF colour differences are accepted by the part 5c amendment.

`page_count(&[u8])` inspects JPEG/PNG headers or TIFF directories, without decoding pixels.
`page(bytes, number, Settings)` uses a **one-based** number and returns
`Pixels { width, height, gray, notes }`: one byte per pixel, rows top to bottom. JPEG and PNG have one
page; TIFF/BigTIFF pages follow directory order in either byte order. Reaching a later TIFF
page never decodes earlier pages. JPEG EXIF IFD0 orientation and TIFF orientation tags apply
all eight rotations/reflections; missing orientation means 1. Malformed JPEG EXIF (including
orientations outside 1–8) decodes unturned with a note. Invalid TIFF orientation tags fail. EXIF subdirectories and next-IFD pointers are not followed.

`jpeg_of(planes, width, height)` is the one thing written here: a baseline JPEG from bare
brightness and colours, for a video that plays on Windows (`jsr-scans`, Playing).

Colour uses Pillow's rounded fixed-point ITU-R 601-2 conversion (0.299 R + 0.587 G + 0.114 B).
PNG expands palettes and low-bit samples, strips 16-bit colour channels to their high byte and
ignores alpha, as converting RGBA to L does. PNG and TIFF 16-bit grey integer samples scale the full 0–65535 range to 0–255, rounded;
this intentionally differs from Pillow's clamping integer-to-L conversion. TIFF supports 8-bit grey/RGB/alpha, palette and CMYK
layouts, packed 1/2/4-bit grey and palette indices, and 32-bit float grey (clamped/truncated
as Pillow convert("L") does), including CCITT fax, LZW, PackBits and Deflate compression.
Group 3 TIFF strips use hayro-ccitt (the tiff crate supports only Group 4), with both 1D and
2D Group 3 encodings, either compressed bit order, and explicit directory/strip bounds. Other
TIFF sample representations fail explicitly. TIFF palettes use the high byte of each 16-bit
map entry, matching Pillow. CMYK converts to RGB with rounded ink/black multiplication before
the fixed-point grey conversion. The local TIFF patch exposes packed palette indices without
converting them; pictures checks the ColorMap length before applying it. Animated PNG contributes only its first image;
no document orientation inference or other picture formats are included.

Display is separate from recognition. A selected opaque 8-bit RGB TIFF sheet can now
be shown with its stored colour samples and TIFF orientation. Other TIFF sample
layouts keep the existing greyscale preview, including fax, palette, CMYK, alpha
and higher bit depths. This is not a colour-managed proof or extended format support.
The requested directory and pixels are read once by the presentation path. A JPEG, PNG or WebP
photo with more pixels than the display asked for is decoded up to the 50,000,000 ceiling and
given smaller, by averaging squares of pixels before it is turned. A TIFF sheet is refused.

HEIC and HEIF photos are not decoded here: HEVC needs a decoder this project does not carry.
`is_heif` knows them by their brands, `page_count` gives one page for a photo with a valid
structure, `heif_incomplete` tells a copy whose picture data ends early, and `exif` returns the
photo's EXIF block for its place and time. All read only the boxes named, with bounded counts
and depth, and refuse sizes past the file. `page` refuses such a photo as unsupported. What the
system's program makes of it (`scans`, "iPhone photos") comes back as a binary PGM, PPM or PNG;
PGM and PPM (`P5`, `P6`, 8 bits, no comments, exact length) are read by `page` and the colour
page only and are no document format: `page_count` refuses them.

`Settings::default()` uses the agreed 50,000,000 pixel ceiling, checked from the selected page's
dimensions before allocating or decoding any page's pixels. The setting can be raised, lowered
or zero. An oversized page returns `Error::OverPixels` ("over pixels"). Invalid/unsupported
input or a decoder error returns `Error::Failed(reason)` ("failed <reason>"): nonempty words
on one line. There is no panic catcher and no replacement image on failure.

Input is capped at 100 MiB (the existing readers' ceiling). Counting TIFF directories has no
page-count cap; the decoder detects cycles. Drawing accepts page numbers through 16,384
(a defensive guess), failing only the requested page beyond that limit. PNG and TIFF retain their
decoder metadata/intermediate-buffer limits (PNG 64 MiB; TIFF IFD values 1 MiB, intermediates
128 MiB and decoded buffers 256 MiB). Those limits may refuse a page below the pixel ceiling.
Local TIFF guards check the complete tile/strip byte size against the existing 128 MiB
intermediate limit before constructing a nested decoder, and check JPEG's own width and height
against its enclosing TIFF chunk before JPEG output allocation (a final strip may be shorter).
The ceiling bounds output pixels, **not all decoder allocations**. Use only in a per-file
helper whose allocator limit and deadline bound intermediates and time (part 5c). No finite
hostile corpus proves panic freedom for every upstream decoder and arbitrary byte string;
the helper contains failures and later pages can use a fresh helper. Product code makes no files.

`cargo test --offline -p jsr-pictures` exercises small stored/built pictures and bounds.
The thin `p5a-pictures` example accepts stdin bytes and `count`, or
`page --page N [--max-pixels N]`, and emits the independent checks' JSON header and grey bytes.
It adds no decoding, default or refusal behavior. The acceptance report records measured RSS
and time, including a page at the default ceiling.

The adapter JSON header includes `notes`; the helper preserves the same notes on each page.

Fallible page-buffer allocation refusal returns `Error::Memory`, distinct from a
content failure. The bounded drawing helper ends on it; the engine counts a
drawing death, so raising the memory bound can retry it. It never becomes a
permanent `drawn failed` record.

`shot(bytes)` reads only a photo's EXIF: the moment of exposure and the position, from the first
directory's exposure and GPS directories, never further. Every offset is checked against the
block; damaged or unfinished notes are no notes, never a failure of the picture.
