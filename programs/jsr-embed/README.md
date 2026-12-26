# jsr-embed

`jsr-embed production CONFIG_JSON` runs B8 embeddings on the CPU. Cargo's package
name is `jsr-embed-runner` and its executable is `jsr-embed`. Pass configuration
as one UTF-8 argv element with `library`, `model.{path,sha256}`,
`tokenizer.{path,sha256}`, `threads` (1 to 8), and the owner's expected
`maker`. The runner computes the maker it reports from the verified file bytes
and the embed version, 512-token limit, masked mean pooling, L2 normalisation and
empty prefix settings. It loads the model and tokenizer from their checked
snapshots. The runtime library is selected by path and hashed before and after
loading. The runner reads local files supplied by the caller.

`jsr-embed look CONFIG_JSON` runs the picture model and `jsr-embed listen CONFIG_JSON` the speech
model in the same way, by the same frames and checks. Their owners are
[look](../../crates/look/README.md) and [listen](../../crates/listen/README.md). For `listen`
the configuration has `library`, `model`, `tokenizer` and `threads`; a passage is up to 60 seconds
of 16-bit samples, 16,000 a second. The answer gives for each passage a u32 word count, then for
each word its start and end in milliseconds and its UTF-8 length, u32 each, and the word. The
speech model may be up to 640,000,000 bytes.

## Wire protocol and bounds

Integers and binary32 values are little endian. Requests start with `EMRQ`,
then a u64 request number starting at 1, a u32 passage count, and a u32 length
with UTF-8 bytes for each passage. Numbers increase by one per request. A request
can carry zero passages for confirmation. A passage can carry zero bytes, which
tokenizes to BOS and EOS.

Each output starts with a u64 payload byte length and a one-byte kind.

| Kind | Body |
| --- | --- |
| 0 | Ready after startup. Two u32-length-prefixed UTF-8 strings for the maker and runtime name/version, the two 32-byte library hashes, then effective threads u32. |
| 1 | UTF-8 startup reason, then nonzero exit. |
| 2 | Echoed request number u64, count u32, then each passage's untruncated token count u32, number count u32 (384), and 384 binary32 values. |
| 3 | Echoed request number u64 and UTF-8 reason, then exit. |

Malformed or partial input, invalid UTF-8, read errors and excess pipelining
exit 65, with a kind 3 failure when a request number was read and stdout can
deliver the frame. The input watcher allows one queued request and exits the
process on EOF even while startup, inference or output is blocked. After malformed
input it gives the failure frame a brief chance to finish before exiting on EOF.

| Bound | Source |
| --- | --- |
| 16 passages | A design guess. |
| 1 to 8 threads | Measured on 12 cores: 8 workers compute 75 to 85 passages a second, 12 no more than 8. |
| 4,096 UTF-8 bytes per passage, at most 65,616 bytes per request | Cut 1 byte limit and fixed vector protocol. |
| 512 model tokens, 2–4,099 untruncated | B8's token budget, with one initial space token and two boundary tokens over the byte-fallback bound. |
| 384 values, at most 24,717 bytes for a vector reply payload | B8's width and the fixed protocol. |
| 65,536 bytes for diagnostic text, up to 65,537 readiness/startup bytes or 65,545 request failure bytes, excluding length prefix | Fixed vector protocol, following the OCR startup diagnostic cap. |
| 512,000,000 bytes per model, 33 MiB for the tokenizer | Shared OCR model cap, above B8's 130,099,079-byte ONNX file, and the tokenizer's B8 JSON cap in `embed`. |
| 60 seconds startup, 30 seconds per exchange, 5 seconds closing | Design estimates, enforced by the calling owner. |

The CPU network takes `input_ids` and `attention_mask` as int64 arrays of shape
`[batch, tokens]` and returns `last_hidden_state` as float32
`[batch, tokens, 384]`. The runner computes each passage alone (batch 1, no
padding). `threads` is the number of workers that share a request's passages and
the one loaded model. Each network run itself uses one thread, so the numbers
don't depend on the worker count or on neighbouring passages. ONNX Runtime's
memory arena and memory pattern stay on here: with them, eight workers peak at
about 420 MB, where four threads without them took about 800 MB.
The embed part pools only masked-in positions and normalises each passage
vector. The owner checks counts, finiteness and unit length within 1e-3, and
confirms the result with a subsequent exchange before using it.

## Dependencies and checks

- [embed](../../crates/embed/README.md) owns B8 tokenizing, token limits, pooling
  and normalisation.
- [Shared model runtime](../model-runtime/README.md) loads checked model bytes,
  creates CPU arrays, and exits the process independently of native work.
- `serde` and `serde_json` parse the typed startup configuration.

Build with `cargo build --offline --release --manifest-path programs/jsr-embed/Cargo.toml`.
The fast check builds, lints, tests and compiles the runner for Windows MSVC.

A runtime library is admitted for a platform by its hash. Before a hash was added, its vectors
were compared with reference vectors: cosine at least 0.99999 for each, and the same ten best files.
The reference data for that comparison is not in this repository.
