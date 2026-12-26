#!/bin/sh
# Run from the repository root. All build output belongs to the supplied folder.
set -eu
command -v python3 >/dev/null 2>&1 || { echo "FAIL scans python3 is required"; exit 1; }
exec python3 -B "crates/scans/slow/run.py" "$@"
