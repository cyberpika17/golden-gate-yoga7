#!/bin/sh
# usage: check.sh <cargo args, without anything after -->; [CHECK_ARGS="..."] goes after --. Own cargo home and own target folder.
. "${YOGA_HOME:-$HOME/golden-gate}/tools/env.sh"
export CARGO_HOME="$G/tools/cargo-check" CARGO_TARGET_DIR="$G/tools/targets/merged" CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_BUILD_JOBS="${CHECK_JOBS:-8}"
cd "$G/stambha-src" && exec cargo "$@" --offline --locked ${CHECK_ARGS:+-- $CHECK_ARGS}
