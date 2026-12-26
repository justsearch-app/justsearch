#!/bin/sh
# plant.sh <variable> <file.cjs> <log> "<fault> <case>": a planted window fault must fail its own test and no other.
fault=${4%% *}; case=${4#* }; log=$3
if env TZ=Europe/Berlin "$1=$fault" node --test --test-reporter=tap "${0%/*}/$2" >"$log" 2>&1 || ! grep -Eq "^not ok [0-9]+ - $case" "$log" || [ "$(grep -c '^not ok ' "$log")" -ne 1 ]; then
 exit 1
fi
echo "$fault: $case failed as planted"
