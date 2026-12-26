#!/bin/bash
# Saves the finished build pieces from the temp area as archives in tools/build-cache. usage: save_build.sh [llvm|tools|boot-src ...]
# Only save a piece when nothing is building in it. restore_build.sh puts them back.
# gzip level 1: the only fast compression built into macOS tar (xz is ~8x slower even with threads; zstd is not shipped).
ROOT="${STELA_BUILD_ROOT:-/tmp/claude-501}"
CACHE="${STELA_BUILD_CACHE:-${YOGA_HOME:-$HOME/golden-gate}/tools/build-cache}"
paths() { case $1 in   # keep the same in restore_build.sh
  llvm) echo llvm21/install;; tools) echo pytools pkgbin glslang wheels cargo-home;; boot-src) echo boot-src spv;; *) return 1;; esac; }

[ $# -gt 0 ] || set -- llvm tools boot-src
for p in "$@"; do paths "$p" >/dev/null || { echo "unknown piece: $p (use llvm, tools, boot-src)" >&2; exit 64; }; done
mkdir -p "$CACHE" && cd "$ROOT" || exit 1
tmp=; trap '[ -z "$tmp" ] || rm -f "$tmp" "$tmp.stamp"' EXIT; trap 'exit 130' INT TERM HUP

save() { local p=$1 a="$CACHE/$1.tar.gz" list d miss= need free want got sum st
  list=$(paths "$p"); tmp="$a.tmp.$$"
  for d in $list; do [ -d "$d" ] || miss="$miss $d"; done
  [ -z "$miss" ] || { echo "SKIPPED $p: missing in $ROOT:$miss"; return 1; }
  need=$(du -skc $list | awk 'END{print $1}'); free=$(df -Pk "$CACHE" | awk 'END{print $4}')
  [ -n "$need" ] && [ -n "$free" ] || { echo "FAILED $p: cannot measure disk space"; return 1; }
  [ "$free" -gt $((need + 1048576)) ] || { echo "FAILED $p: needs up to $((need/1024)) MB plus 1 GB spare, only $((free/1024)) MB free"; return 1; }
  echo "saving $p ($((need/1024)) MB unpacked)"
  : > "$tmp.stamp" || return 1; sleep 1
  # --format pax keeps sub-second times (the default format drops them); hdrcharset=BINARY keeps accented names byte for byte.
  COPYFILE_DISABLE=1 /usr/bin/tar --format pax --no-mac-metadata --no-xattrs --no-acls --no-fflags --gzip --options gzip:compression-level=1,pax:hdrcharset=BINARY -cf "$tmp" $list ||
    { echo "FAILED $p: tar reported an error; the earlier archive is untouched"; return 1; }
  # tar does not notice damaged gzip data, so gzip -t checks the checksum of the whole stream.
  /usr/bin/gzip -t < "$tmp" || { echo "FAILED $p: archive does not read back"; return 1; }
  # Without !mac-ext, macOS tar silently drops some files named ._something.
  got=$(set -o pipefail; /usr/bin/tar --options 'tar:!mac-ext' -tf "$tmp" | wc -l) || { echo "FAILED $p: archive does not list"; return 1; }
  want=$(find $list -print0 | tr -dc '\0' | wc -c)
  [ $got -eq $want ] || { echo "FAILED $p: $want items on disk, $got in the archive"; return 1; }
  d=$(find $list -newercm "$tmp.stamp" -print | head -3)
  [ -z "$d" ] || { echo "FAILED $p: files changed during the save (is a build running?):"; echo "$d"; return 1; }
  sum=$(/usr/bin/shasum -a 256 < "$tmp" | cut -d' ' -f1); [ ${#sum} = 64 ] || return 1
  # .sha256.new covers a stop between the two renames; restore accepts either.
  echo "$sum  $p.tar.gz" > "$a.sha256.new" && sync && mv -f "$tmp" "$a" && mv -f "$a.sha256.new" "$a.sha256" || { echo "FAILED $p: could not put the archive in place"; return 1; }
  echo "OK $p: $(($(stat -f %z "$a")/1048576)) MB, $((got)) items, $a"; }

bad=0
for p in "$@"; do save "$p" || bad=1; [ -z "$tmp" ] || rm -f "$tmp" "$tmp.stamp"; tmp=; done
exit $bad
