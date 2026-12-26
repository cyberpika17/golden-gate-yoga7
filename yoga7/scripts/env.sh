# Source this: Rust and caches for the Stambha build, all inside golden gate/tools.
G="${YOGA_HOME:-$HOME/golden-gate}"
export CARGO_HOME="$G/tools/cargo" RUSTUP_HOME="$G/tools/rustup"
export PATH="$G/tools/rust/bin:$PATH"
export CARGO_HTTP_CAINFO=/etc/ssl/cert.pem   # certificate checks stay on, read from this file
export CARGO_TARGET_DIR="$G/tools/target"
export SDKROOT="/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
export CC=/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/clang
export CLANG="$CC"
export CARGO_BUILD_JOBS=12
