#!/bin/sh
# usage: boot_build.sh [cargo build args]; builds stela.efi from the synced copy, never touches a disk
. "${YOGA_HOME:-$HOME/golden-gate}/tools/env.sh"
export CARGO_HOME="$G/tools/cargo-check"
B=/tmp/claude-501/boot-src
export CARGO_TARGET_DIR="$B/target/boot"
export CARGO_BUILD_JOBS=12 CARGO_INCREMENTAL=0
unset CC
cd "$B/crates/stela-boot" && exec cargo build --locked --target x86_64-unknown-uefi "$@"
