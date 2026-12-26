#!/bin/sh
# The code rules (docs/code-rules.md). Exit 0 only if every rule holds. Run from the repository root.
set -u
fail=0
no() { echo "RULE BROKEN: $*"; fail=1; }

# H1: one workspace: the only manifests are the root and crates/*/ (vendored sources excepted);
# every crate takes its dependencies from the workspace list and inherits the lints.
extra=$(find . -name Cargo.toml -not -path './vendor/*' -not -path './target/*' -not -path './ref/*' -not -path './work/*' | grep -vE '^\./(Cargo\.toml|crates/[^/]+/Cargo\.toml|programs/(jsr-ocr|jsr-embed|model-runtime)/Cargo\.toml)$')
[ -z "$extra" ] || no "manifests outside the workspace layout: $extra"
for m in crates/*/Cargo.toml; do
  if [ "$m" != crates/confine/Cargo.toml ]; then
    grep -q '^\[lints\]' "$m" && grep -A1 '^\[lints\]' "$m" | grep -q 'workspace = true' || no "$m does not inherit the workspace lints"
  fi
  awk '/^\[(target\..*\.)?(dev-|build-)?dependencies\]/{d=1;next} /^\[/{d=0} d && NF && $0 !~ /^[A-Za-z0-9_-]+\.workspace = true$/ && $0 !~ /^[A-Za-z0-9_-]+ = \{ workspace = true, optional = true \}$/ {print FILENAME": "$0}' "$m" | while read -r l; do echo "RULE BROKEN: dependency not from the workspace list: $l"; done | grep . && fail=1
  grep -nE '^\[(.*\.)?(dev-|build-)?dependencies\.' "$m" && no "$m declares a dependency as its own table"
done
# H2 checked in rules_check.py, including the confine lint table.
# Integration-test files (crates/*/tests/) may switch the panic lints off; unsafe_code never.
# Lint groups that would include them (clippy::all, clippy::restriction, warnings) count too.
if grep -rnE --exclude-dir=tests '(allow|expect)\([^)]*clippy::(unwrap_used|expect_used|panic|todo|unimplemented|unreachable|all|restriction)\b' crates \
  || grep -rnE '(allow|expect)\(([^)]*[ ,])?warnings\b' crates; then
  no "a denied lint is switched off above"
fi
# H4: each part has its description.
for c in crates/*/; do [ -s "$c/README.md" ] || no "$c has no README.md"; done
# H8, H9: workspace layers and file owners.
python3 -I -B tools/rules_check.py . || no "rules 2, 8 and 9"
# Rules 1 and 2: standalone model runners share one native-code boundary.
python3 -I -B tools/ocr_rules.py . || no "P4-5 runtime boundary"
if [ "${1-}" = --structure-only ]; then
  [ $fail -eq 0 ] && echo "all structural rules hold"
  exit $fail
fi
# H4, H5: every test program of the selected parts, twice without a commit; compare every test's name and outcome.
# Select before any Cargo command can normalise a changed Cargo.lock.
python3 -I -B tools/checks.py tests "$@" || no "tests"
# H2, H3 and all other warnings: clippy over everything, warnings are errors.
cargo clippy --offline -q --workspace --all-targets --features jsr/letter -- -D warnings || no "clippy"
# H7: sizes, reported only.
python3 -I -B tools/sizes.py . || no "sizes and library count"
[ $fail -eq 0 ] && echo "all rules hold"
exit $fail
