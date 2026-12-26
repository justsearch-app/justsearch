#!/bin/sh
# Standalone program: Linux build/lint/tests twice, formatting, Windows compilation.
set -u
fail=0
program=${1-jsr-ocr}
case "$program" in
  jsr-ocr|jsr-embed) manifest=programs/$program/Cargo.toml ;;
  *) echo "unknown standalone runner $program" >&2; exit 2 ;;
esac
start=$(date +%s)
cargo build --offline --manifest-path "$manifest" || fail=1
cargo clippy --offline --manifest-path "$manifest" --all-targets -- -D warnings || fail=1
one=$(mktemp)
two=$(mktemp)
trap 'rm -f "$one" "$two"' EXIT HUP INT TERM
cargo test --offline --manifest-path "$manifest" -- --color never > "$one" 2>&1 || fail=1
cargo test --offline --manifest-path "$manifest" -- --color never > "$two" 2>&1 || fail=1
cat "$one"
# Compare test identities and outcomes, excluding compiler and elapsed-time messages.
python3 -I -B - "$one" "$two" <<'PY' || fail=1
from pathlib import Path
import re
import sys
outcomes = [sorted(re.findall(r"^test .+ \.\.\. .+$", Path(p).read_text(), re.M)) for p in sys.argv[1:]]
if not outcomes[0] or outcomes[0] != outcomes[1]:
    sys.exit("CHECK FAILED: standalone tests absent or changed between runs")
print(f"standalone tests compared by name: {len(outcomes[0])} in both runs")
PY
cargo fmt --manifest-path "$manifest" --check || fail=1
cargo clippy --offline --manifest-path "$manifest" --all-targets --target x86_64-pc-windows-msvc -- -D warnings || fail=1
echo "standalone $program check: $(($(date +%s) - start)) s; exit $fail"
exit $fail
