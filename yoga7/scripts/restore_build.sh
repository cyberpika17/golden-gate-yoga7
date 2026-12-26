#!/bin/bash
# Unpacks the saved build pieces back into the temp area. usage: restore_build.sh [--force] [llvm|tools|boot-src ...]
# Refuses if a piece is already there; --force moves the existing one to replaced-<piece>-<time>, never deletes it.
ROOT="${STELA_BUILD_ROOT:-/tmp/claude-501}"
CACHE="${STELA_BUILD_CACHE:-${YOGA_HOME:-$HOME/golden-gate}/tools/build-cache}"
paths() { case $1 in   # keep the same in save_build.sh
  llvm) echo llvm21/install;; tools) echo pytools pkgbin glslang wheels cargo-home;; boot-src) echo boot-src spv;; *) return 1;; esac; }

force=; pieces=
for x in "$@"; do case $x in --force) force=1;; *) paths "$x" >/dev/null || { echo "unknown piece: $x (use llvm, tools, boot-src)" >&2; exit 64; }; pieces="$pieces $x";; esac; done
[ -n "$pieces" ] || pieces="llvm tools boot-src"
mkdir -p "$ROOT" && cd "$ROOT" || exit 1
stage=; clean() { [ -z "$stage" ] || { chmod -R u+rwX "$stage" 2>/dev/null; rm -rf "$stage"; }; stage=; }
trap clean EXIT; trap 'exit 130' INT TERM HUP
exists() { [ -e "$1" ] || [ -L "$1" ]; }

restore() { local p=$1 a="$CACHE/$1.tar.gz" list d have= sum ok= f old
  list=$(paths "$p")
  [ -f "$a" ] || { echo "SKIPPED $p: no archive at $a"; return 1; }
  for d in $list; do exists "$d" && have="$have $d"; done
  [ -z "$have" ] || [ -n "$force" ] || { echo "REFUSED $p: already in $ROOT:$have (--force moves it aside)"; return 1; }
  sum=$(/usr/bin/shasum -a 256 < "$a" | cut -d' ' -f1)
  for f in "$a.sha256" "$a.sha256.new"; do [ -f "$f" ] && [ ${#sum} = 64 ] && [ "$(cut -d' ' -f1 "$f")" = "$sum" ] && ok=1; done
  [ -n "$ok" ] || { echo "FAILED $p: SHA-256 missing or does not match, nothing changed"; return 1; }
  # Unpack beside the target first, so a failed unpack never leaves half a piece or disturbs an existing one.
  stage=$(mktemp -d "$ROOT/restoring-$p-XXXXXX") || return 1
  # Without !mac-ext, macOS tar silently drops some files named ._something.
  /usr/bin/tar --options 'tar:!mac-ext' -xpf "$a" -C "$stage" --no-mac-metadata --no-xattrs --no-acls --no-fflags || { echo "FAILED $p: unpacking error, nothing changed"; return 1; }
  for d in $list; do [ -d "$stage/$d" ] || { echo "FAILED $p: $d is not in the archive, nothing changed"; return 1; }; done
  if [ -n "$have" ]; then old=$(mktemp -d "$ROOT/replaced-$p-$(date +%Y%m%d-%H%M%S)-XXX") || return 1
    for d in $have; do mkdir -p "$old/$(dirname "$d")" && mv "$d" "$old/$d" || { echo "FAILED $p: could not move $d aside; anything already moved is in $old"; return 1; }; done
    echo "moved the existing$have to $old"; fi
  for d in $list; do exists "$d" && { echo "FAILED $p: $d appeared during the restore"; return 1; }
    mkdir -p "$(dirname "$d")" && mv "$stage/$d" "$d" || { echo "FAILED $p: could not put $d in place"; return 1; }; done
  echo "OK $p restored to $ROOT"; }

bad=0
for p in $pieces; do restore "$p" || bad=1; clean; done
exit $bad
