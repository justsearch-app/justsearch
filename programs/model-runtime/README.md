# Shared model runtime

This standalone library serves jsr-ocr and jsr-embed. It loads a caller-selected
ONNX Runtime library and creates a CPU session from the exact bytes supplied.
The model runners verify the file snapshots against the caller's SHA-256 before
creating sessions. The load and run-array interface keeps model processing
independent of the executor.

Each session uses the requested number of intra-op threads, one inter-op thread
and graph optimizations. The caller chooses whether the runtime keeps its working
memory (CPU memory arena and memory pattern). jsr-embed does, jsr-ocr does not,
because its large pages would hold gigabytes. Several threads may run one loaded
model at once.
The executor accepts a float input for OCR or two named int64 arrays for B8.
Both produce one float array. The speech model gives token numbers instead (`run_tokens`). For B8, the executor verifies the requested
three-dimensional output shape before copying it. The shared rank and element
limits follow the prior OCR array bounds of eight axes and 64,000,000 values.

`src/native.rs` owns all C API handles and contains the process exit used by the
runners' stdin watchers. The watcher exits independently of the runtime so
native loader locks or an active model run cannot delay process termination.

## Dependencies

- `ort-sys` 2.0.0-rc.15 with API 17 and `disable-linking` describes the ONNX
  Runtime C API. Dynamic loading keeps the library selection with the caller.
- `libloading` 0.7.4 loads the native library and its `OrtGetApiBase` entry point
  from the offline vendored version available on Linux and Windows.
- `sha2` verifies model snapshots and streams the library file fingerprint
  before and after loading for the vector runner.
