#!/bin/bash
# Cargo in one agent's own copy of the code, one at a time and at low priority. usage: area.sh <area> <cargo args>
# Each copy has its own target folder: with a shared one cargo silently reuses another copy's builds (paths are relative).
. "${YOGA_HOME:-$HOME/golden-gate}/tools/env.sh"
a=$1; shift; cd "$G/tools/work/$a" || exit 1
export CARGO_HOME="$G/tools/cargo-check" CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_DIR="$G/tools/targets/$a"
exec /usr/bin/lockf -k /tmp/claude-501/area-cargo.lock nice -n 10 cargo "$@" --offline --locked
