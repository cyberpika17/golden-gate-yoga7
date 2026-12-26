#!/bin/sh
# Build the driver tests once, then run the RTL8922AE's (with the real firmware file) and every Realtek test side by side.
G="${YOGA_HOME:-$HOME/golden-gate}"; T="${TMPDIR:-/tmp}"
"$G/tools/scripts/check.sh" test -p stela-driver-net --lib --no-run > "$T/build.txt" 2>&1 || { grep -E '^error' -A8 "$T/build.txt" | head -60; exit 1; }
BIN=$(sed -n 's/.*Executable.*(\(.*\))$/\1/p' "$T/build.txt" | tail -1)
cd "$G/stambha-src/crates/stela-driver-net" || exit 1
STELA_RTL8922A_FIRMWARE="$G/tools/firmware/rtw8922a_fw-4.bin" "$BIN" realtek::be:: --include-ignored --nocapture > "$T/be.txt" 2>&1 &
"$BIN" realtek > "$T/all.txt" 2>&1 &
wait
for f in be all; do echo "== $f"; grep -E 'FAILED|panicked|test result' -A3 "$T/$f.txt" | head -50; done
