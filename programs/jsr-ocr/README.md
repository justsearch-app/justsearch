# jsr-ocr

A standalone, CPU-only model executor, production runner and scans part 4 check entry point.
The program lives outside the root Cargo workspace and uses the
[shared model runtime](../model-runtime/README.md) for native calls. OCR runs its
page steps in `jsr-recognize` through `Network::run(Array) -> Array`. The caller
supplies model paths and trusted SHA-256 values and selects the native library
by path. The loaded library outlives every session and its environment.

ONNX Runtime was chosen for the current models by the maintainer on 2026-11-16, following the
project's model experiments. Keeping it behind the array interface makes a later replacement
local. Each CPU session explicitly calls DisableCpuMemArena, DisableMemPattern,
SetIntraOpNumThreads(caller's value), SetInterOpNumThreads(1), and enables graph optimizations.
Every model is bounded, read and SHA-256 checked before session creation. The checked bytes are
passed to CreateSessionFromArray, so swapping the path cannot change what is loaded. A failed
hash on any model prevents any model run for that request, including when sessions are cached.
Errors name the path and cause. Library files are trusted executable code, chosen by the caller.

Build from the repository root, entirely offline, using the same vendor directory:

```
cargo build --release --offline --manifest-path programs/jsr-ocr/Cargo.toml
```

The no-argument mode exposes the pre-written P4 check-adapter protocol: one JSON request per
stdin line, one JSON answer per stdout line, flushed; diagnostics/timing on stderr. Requests
contain `library`, `threads`, `models.{det,ori,rec}.{path,sha256}`, `dictionary_yml`, and
`image.png` (grey8 PNG) or `image.{gray8,width,height}` (raw grey). Responses contain `lines` with
`text` and four `corners`, or `error`. Complete native lines (including confidence) are
retained as `native {JSON}` records on stderr; the adapter preserves text, coordinates and order. The zero-by-zero request reaches the same
grey-page API as all other pages. Sessions persist for identical model/library/thread settings;
a different setting loads fresh sessions. Closing input exits normally. This is a test entry
point; production transport and the P3 watcher are described below.
The standalone project has a separate `target/`. `tools/check.sh` builds, lints, tests it twice,
checks formatting, and compiles it for Windows MSVC. Windows execution is a separate check.

Bounds (guesses unless agreed/model-derived): JSON request 65,536 bytes, model 512,000,000 bytes,
dictionary 10,000,000 bytes, PNG stream 256,000,000 bytes; PNG decoder allocation budget twice
the agreed 50M pixel ceiling. Only grey8 PNGs are accepted by this entry point. Recognition's
pixel/array/crop bounds are in its README. Output is bounded by detector contour count and the
reader's maximum width/vocabulary. No external file is created or changed by the program.

Dependencies, all offline in the root `vendor/` and pinned in this project's Cargo.lock:

- `jsr-recognize`: the runtime-independent page pipeline.
- [Shared model runtime](../model-runtime/README.md) verifies model snapshots
  and supplies the CPU float-array executor and the EOF watcher exit.
- `png` 0.17.16: decode reference grey pixels for the check entry point only; the future picture
  reader owns general picture decoding. Brings bitflags, crc32fast, fdeflate, flate2, miniz_oxide
  and their checksum support. zlib-rs is vendored for flate2's optional feature resolution, unused.
- `serde_json` 1.0.157: bounded check requests and deterministic responses with proper escaping;
  brings serde/serde_core, itoa, memchr and zmij. serde_derive is vendored for optional resolution,
  unused by the program.
- `sha2` in tests supplies the expected model hash for the loader test.

The native API wrapper owns sessions, options, arrays, shape records and memory information
with deterministic cleanup on errors. OCR uses the CPU float, one-input/one-output interface.
Shape, type and element-count checks precede reads from native output storage. The small
load and array interface lets OCR use a different executor.

## Measurements, 2026-11-16

Development references: 116 grey PNGs, PaddleOCR 3.7.0/PaddleX 3.7.2, the supplied PP-OCRv6
small files and ONNX Runtime 1.31.1 CPU. Mean distinct true-word recall (the fixed P4 scorer):

| Group | Pictures | This program | PaddleOCR |
|---|---:|---:|---:|
| OHR upright | 24 | 0.974626 | 0.975155 |
| OHR turned | 72 | 0.957145 | 0.948976 |
| German originals | 10 | 0.951264 | 0.951902 |
| German photos | 10 | 0.671882 | 0.677184 |

Each group passes the agreed Paddle-minus-0.01 margin. All 116 pictures produced byte-identical
lines twice in one process and in a fresh process; complete native lines including confidence
were compared too. A/B/A also matched on both native and adapter lines. The fixed per-picture
text/corner report records differences. Retained-line order differs on three turned table or
column pages where corner changes cross Paddle's strict 10-pixel row threshold; annotated PNGs
and correspondence records accompany the evidence for independent review. General layout and
page orientation remain outside this part.

The real fast check and planted suite passed, including standalone Linux build/lint/tests twice,
formatting and Windows MSVC compilation. Structural plants reject executor dependencies/types
in recognize and native code in a second program file. A golden pixel test pins OpenCV's 8-bit
bilinear intermediate rounding, with a plant that restores the incorrect full-precision sum.
A version-matched forwarding-library audit recorded arena disablement and requested thread
settings for all three models, exact creation-byte hashes, and zero model runs for every loader
error. The pre-written scripts deliberately leave reading-order and source/API audits for
manual judgment; those traces and reviews are provided separately.

| Threads | Load-only seconds | Median s/page | 90th percentile | Peak RSS KiB | 1-minute load range |
|---:|---:|---:|---:|---:|---:|
| 1 | 0.117 | 9.690 | 14.350 | 1,773,204 | 3.68–20.37 |
| 4 | 0.159 | 5.389 | 10.434 | 1,775,452 | 11.39–42.41 |

Load-only is the instrumented library/model verification and session-creation block; the first
request also validates all hashes and reads the dictionary before that block. Cold start plus
first page was 6.679 s and 3.970 s respectively. Steady samples include the check transport,
PNG decoding and per-request hash/dictionary validation, after one warm-up page. Each sample
retains before/after load averages. For context, the supplied earlier PaddleOCR figure is
5–9 seconds/page on one core; it was measured separately.

All seven fixed pixel-edge cases returned normally. The 10,000×5,000 ceiling fixture peaked at
1,194,096 KiB; the reported fixture figure used by the check was 1.2 GiB (1,258,292 KiB), rounded
from preliminary measurement. These are GNU time peak RSS measurements of the product process,
including model loading. The table above measures persistent processes over the entire varied
reference set. The 50M limit bounds page pixels; memory also depends on shapes and process history.

Code-size figures, excluding blank lines and vendor: recognize 0 → 944 product / 117 test lines;
standalone program 0 → 496 product / 22 test lines; tools 2493 → 2703 lines. The existing jsr
normal graph stays at 40 dependencies (10 workspace, 30 external); this standalone program has
26 (recognize plus 25 external, of which five are direct). Before this part it did not exist.

## Production protocol and bounds

`jsr-ocr production CONFIG_JSON` loads once before accepting pages. CONFIG_JSON has
`library`, `models.{det,ori,rec,cyr,kor}.{path,sha256}`, `dictionary_yml`, `cyrillic_yml`, `korean_yml`,
`threads` and `pixel_ceiling` (at most 50,000,000). Configuration is one argv element, without
shell parsing. It uses the same dictionaries, checked-byte loader and recognition
function as the P4 mode. Later pages never reopen model paths. There is no download.
The no-argument P4 check mode remains available with its original outputs.

All integers and IEEE f32 values below are little endian. A page request is `P3RQ`
(four ASCII bytes), request number u64, width u32, height u32, payload length u64,
then that many grey bytes in row order. Dimensions must multiply without overflow to the payload
length; each dimension and the product must fit the configured ceiling. The
complete header is checked before allocating or reading any pixels. A short
payload declaration (rather than only a short stream) is therefore an error.
Zero dimensions follow GrayPage's rules, including an empty zero-by-zero page.
Malformed/partial framing, input read errors or excess pipelining end the
process with exit 65. Idle EOF exits 0. The watcher performs no diagnostic IO,
so even a full or locked stderr cannot delay termination.

Every output frame is payload length u64, followed by one kind byte and its body:

- 0: ready, no body; emitted once after successful loading.
- 1: startup failure, UTF-8 reason (at most 65,536 bytes), then nonzero exit.
- 2: lines, echoed request number u64, count u32, then for each line: UTF-8 byte length
  u32, text bytes, eight f32 corner coordinates (x,y in the original order), confidence f32.
- 3: page failure, echoed request number u64, UTF-8 reason, then exit. No partial page
  is reported as success.

The owner starts request numbering at 1 and increments it for every page,
without reuse within a runner. Both successful and failed page answers echo that number.
The owner continuously reads output, including between calls. Unrequested output,
duplicate answers or an answer for another number are protocol violations: the
runner is ended and reaped, and the affected/next call returns died. Bytes arriving
after a successful call cannot revoke that return; they invalidate that runner.
One owner sends one page and consumes one answer before sending another. At most
one page may queue during native work; excess pipelining ends the process. A
separate stdin thread confirms readiness before opening the native library.
Exit 70 means it lost its startup receiver before native work began. It never blocks
on the native worker or on a full queue. EOF (including within a partial frame)
exits the entire process immediately, including during a stuck library constructor,
session load or Run. This deliberately bypasses native destructors which can also
hang. Normal owner cleanup kills and reaps; after owner death the same pipe EOF
watcher ends the orphan. No child process or extra platform API is needed. The stdin thread uses `_exit` on Unix and self-`TerminateProcess` on Windows,
within the shared native runtime, to avoid loader-lock waits in libc exit or DLL cleanup.
Windows execution is part 7.

The **maximum page answer payload is 153,720,013 bytes**:
`1 + 8 + 4 + 3000 * (4 + 800 * 64 + 8 * 4 + 4)`. The header adds eight wire bytes.
For the supported PP-OCRv6 small models, the detector keeps at most 3000 contours;
recognition input width is at most 3200 and the supplied reader's horizontal
stride is four, hence at most 800 CTC steps per line. Each dictionary label is at
most 64 UTF-8 bytes; CTC emits at most one label per step. Four corners and confidence
use nine f32 values (36 bytes). This bound covers every page up to the pixel
ceiling; shrinking that ceiling cannot increase it. A model returning more lines
or text, or nonfinite values, gives a named error, never truncation. Other model
architectures require reviewing this bound. Startup errors have the separate
65,537-byte payload bound. Owners reject an excessive declared frame length
before reading its body; in-bound bodies grow only as bytes arrive. EOF, malformed
UTF-8, nonfinite values, extra/trailing fields or excessive counts are failures.

Checks with real processes can drive the real owner through
`cargo build --offline -p jsr-engine --example runner_owner`. It contains no
transport, deadlines, retries or cleanup. Its caller-error and unwind operations
exercise destruction through a real caller error and caught Rust unwinding.
EOF drops the owner. The deterministic fast tests do not cover blocking inside the
native library, hostile processes or native output parity.

Production dictionary identity is pinned to SHA-256
`ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1`
(the supplied line reader's complete `inference.yml`), the Cyrillic reader's to
`37370895cba74f07da393c4f099a4f8967bb478b068cf541769ab083aae2b822` and the Korean one's to
`a494b6cdf5e864473644c54903bc56ceeb197486476230f361393704b5cab635`. Each is read once, hashed
before parsing or native session loading, and that same byte snapshot supplies
`PostProcess.character_dict` for every page. Replacing it after loading cannot
alter this process; a later production start rechecks and refuses changed bytes.
The original no-argument P4 transport retains its check-mode behavior.
