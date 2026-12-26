#!/bin/sh
# The fast check; optional commit selects affected tests, never workspace-wide checks.
# Run from the repository root.
set -u
start=$(date +%s)
fail=0
# Run the version guard first, so an older reader's own assertion cannot hide its diagnostic.
cargo test --offline --locked -q -p jsr-extract --test versions || fail=1
python3 -I -B tools/check_time.py --self-test || fail=1
# Dev-only check of the shipped Letter controls. The desktop app needs no Node runtime.
if command -v node >/dev/null 2>&1; then
  TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/*.cjs || fail=1
else
  echo "window clue controls: not run (Node unavailable)"
fi
tools/rules.sh "$@" || fail=1
if cargo fmt --all --check; then
  echo "format: whole workspace checked"
else
  echo "CHECK FAILED: format"; fail=1
fi
# With the window and without it: the programs that read files are built apart, with fewer parts of Windows at hand.
if cargo clippy --offline -q --workspace --all-targets --features jsr/letter --target x86_64-pc-windows-msvc -- -D warnings &&
  cargo clippy --offline -q --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings; then
  echo "windows: compiles (clippy, warnings are errors; not run)"
else
  echo "CHECK FAILED: windows compile"; fail=1
fi
# Standalone model programs use one native runtime.
sh tools/ocr_check.sh || fail=1
sh tools/ocr_check.sh jsr-embed || fail=1
env -u ORT_DISABLE_TELEMETRY python3 -I -B tools/runtime_quiet_check.py || fail=1
if ! cargo fmt --manifest-path programs/model-runtime/Cargo.toml --check; then
  echo "CHECK FAILED: shared runtime format"; fail=1
fi
if ! cargo clippy --offline --manifest-path programs/model-runtime/Cargo.toml --all-targets -- -D warnings; then
  echo "CHECK FAILED: shared runtime clippy"; fail=1
fi
took=$(($(date +%s) - start))
echo "fast check total: $took s"
python3 -I -B tools/check_time.py $took $((1 - fail)) "$@"
[ $fail -eq 0 ] && echo "fast check passed"
exit $fail
