# Data for the checks

For developers. Building JustSearch and running its tests need no data from outside this
repository: every document in the tests was made for them or is built by the test itself.

## Programs the checks use

| For | You need |
|---|---|
| Building | Rust (last tried with 1.99.1), and on Linux a C compiler and the development files of GTK 3 and WebKitGTK 4.1 |
| `cargo test` | also Python 3, as some tests start scripted stand-ins for the model programs, and on Linux `bubblewrap` with `--ro-bind-fd` for six tests of the part `sys` |
| The window's page code, `node --test crates/jsr/src/bin/letter/checks/*.cjs` | Node, with `TZ=Europe/Berlin` |
| `tools/check.sh` | also Clippy, rustfmt, Git and the Rust target `x86_64-pc-windows-msvc` |
| `tools/slow.sh` | also `strace` and GNU `time` |
| `tools/windows.sh` | QEMU/KVM, a MinGW-w64 linker, the Rust target `x86_64-pc-windows-gnu` and a Windows 11 image of your own |

## Checks that need something from outside

None of these runs by itself.

- `crates/jsr/slow/routes_real.py` reads a scan with the real programs. It takes Tesseract with its
  language files, the PP-OCRv6 models and ONNX Runtime; its first lines show the call.
- Tests marked `#[ignore]` say in their reason what they need, such as an index of many files, a
  model or an older version of `jsr`.
- `tools/places_pack.py` builds the list of places in `crates/places/data` again. It takes the public
  GeoNames, CLDR and Natural Earth files that its first lines name. The built list is in the
  repository.
- Measures C, D and E in [Building and checks](building-and-checks.md#measures-of-the-slow-check) run
  on any folder of documents you choose.
- The trials of the [installers](../packaging/README.md) start a clean Windows or Ubuntu machine and
  take the models as a folder.

## What was measured elsewhere

Some descriptions of the parts give figures from public collections of documents, mail or scans,
such as the Enron mail. Those collections can't be passed on here, so these figures can't be
repeated from this repository alone.
