#!/bin/sh
# Run from the repository root. All build and fixture output belongs to the supplied folder.
set -eu
command -v python3 >/dev/null 2>&1 || { echo "FAIL engine python3 is required"; exit 1; }
exec python3 -B "crates/engine/slow/run.py" "$@"
