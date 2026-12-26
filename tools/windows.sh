#!/bin/sh
# Runs the tests inside a Windows 11 virtual machine, or builds its base machine; see tools/windows.py.
# Run from the repository root.
exec python3 -I -B tools/windows.py "$@"
