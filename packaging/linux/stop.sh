#!/bin/sh
# One script for prerm, postinst and postrm: programs of this package that still work are ended before their
# files go, and once more after they went. The index is safe to stop at any moment; a run continues next time.
set -e
trap '' PIPE # nobody may be reading our one line
case "$(basename "$0").$1" in
  *.prerm.remove|*.prerm.upgrade|prerm.remove|prerm.upgrade) which='/usr/lib/justsearch-desktop/*' ;;
  *.postinst.configure|postinst.configure|*.postrm.remove|postrm.remove) which='/usr/lib/justsearch-desktop/* (deleted)' ;;
  *) exit 0 ;;
esac
# The one permission of packaging/linux/apparmor comes and goes with the programs. A system without it, or one that
# refuses it, installs all the same: Settings then says what cannot be opened.
rule=/etc/apparmor.d/justsearch-desktop
if [ -f $rule ] && aa-enabled --quiet 2>/dev/null; then
  case "$(basename "$0").$1" in
    *postinst.configure) apparmor_parser -r -T $rule 2>/dev/null || true ;;
    *prerm.remove) apparmor_parser -R $rule 2>/dev/null || true ;;
  esac
fi
# What root's side of an update kept for itself (crates/update/src/bin/justsearch-renew.rs).
case "$(basename "$0").$1" in *postrm.remove) rm -rf /var/lib/justsearch-renew ;; esac
tries=0
while [ $tries -lt 15 ]; do
  found=
  for exe in /proc/[0-9]*/exe; do
    at=$(readlink "$exe" 2>/dev/null) || continue
    # shellcheck disable=SC2254 # a pattern on purpose
    case "$at" in $which) pid=${exe#/proc/}; found="$found ${pid%/exe}" ;; esac
  done
  [ -n "$found" ] || break
  [ $tries -gt 0 ] || echo "JustSearch Desktop is working and is closed for this change. Nothing is lost." || true
  # shellcheck disable=SC2086 # several process numbers
  if [ $tries -lt 10 ]; then kill $found 2>/dev/null || true; else kill -KILL $found 2>/dev/null || true; fi
  tries=$((tries + 1))
  sleep 1
done
exit 0
