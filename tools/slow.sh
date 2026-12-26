#!/bin/sh
# Slow checks for the same affected parts as tools/check.sh. Run from the repository root.
set -eu
exec python3 -I -B tools/checks.py slow "$@"
