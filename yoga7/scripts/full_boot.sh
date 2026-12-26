#!/bin/bash
# Full stela.efi with graphics, all in the temp build copy; never touches a disk. usage: full_boot.sh [first stage 1-4]
. "${YOGA_HOME:-$HOME/golden-gate}/tools/env.sh"
T=/tmp/claude-501; L=$T/llvm21/install; B=$T/boot-src; X=/Applications/Xcode.app/Contents/Developer
S="$G/tools/src"; CM="$G/tools/dl/gfx/cmake/cmake-4.5.2-macos-universal/CMake.app/Contents/bin/cmake"
export SDKROOT=$X/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk
export PATH=$T/pkgbin:$L/bin:$T/glslang/bin:$T/pytools/bin:$PATH CARGO_HOME=$T/cargo-home
export CLANG=$L/bin/clang STELA_GPU_PYTHON=$T/pytools/bin/python3 PKG_CONFIG_PATH=$B/.tools/spirv/lib/pkgconfig
export PIP_NO_INDEX=1 CARGO_BUILD_JOBS=12 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0; unset CC CXX RUSTFLAGS CARGO_TARGET_DIR
export STELA_APP="$G/tools/out/Stela.app"; [ -f "$STELA_APP/Contents/Info.plist" ] || { echo "STOP: $STELA_APP missing (guest/stela-app/build.sh makes it)"; exit 2; }
from=${1:-1}; mkdir -p $T/logs
stage() { n=$1; name=$2; shift 2; [ $n -lt $from ] && return; s=$(date +%s); "$@" > $T/logs/$name.txt 2>&1; r=$?
  echo "stage $n $name exit $r in $(( $(date +%s) - s ))s"; [ $r = 0 ] || { grep -v 'xcrun\|DVT' $T/logs/$name.txt | tail -25 | cut -c1-400; exit $r; }; }
spirv() ( set -e; P=$B/.tools/spirv; D=$X/Toolchains/XcodeDefault.xctoolchain/usr/bin
  c=(-G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DCMAKE_INSTALL_PREFIX=$P -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_C_COMPILER=$D/clang -DCMAKE_CXX_COMPILER=$D/clang++ -DCMAKE_AR=$D/ar -DCMAKE_RANLIB=$D/ranlib -DCMAKE_OSX_SYSROOT=$SDKROOT)
  mkdir -p $T/spv; for d in spirv-tools spirv-tools-headers spirv-translator spirv-translator-headers; do rsync -a "$S/$d" $T/spv/; done
  "$CM" -S $T/spv/spirv-tools -B $T/spv/b1 "${c[@]}" -DSPIRV-Headers_SOURCE_DIR=$T/spv/spirv-tools-headers -DSPIRV_SKIP_TESTS=ON -DSPIRV_SKIP_EXECUTABLES=ON -DSPIRV_WERROR=OFF
  "$CM" --build $T/spv/b1 -j 12; "$CM" --install $T/spv/b1
  "$CM" -S $T/spv/spirv-translator -B $T/spv/b2 "${c[@]}" -DLLVM_DIR=$L/lib/cmake/llvm -DLLVM_EXTERNAL_SPIRV_HEADERS_SOURCE_DIR=$T/spv/spirv-translator-headers -DLLVM_SPIRV_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_TESTS=OFF
  "$CM" --build $T/spv/b2 -j 12; "$CM" --install $T/spv/b2 )
cd $B
stage 1 spirv spirv
stage 2 xtask cargo build --locked -p xtask
stage 3 nvk target/debug/xtask gpu nvk --jobs 12
echo "Vulkan drivers: $(tr '\n' ' ' < target/gpu/nvk/vulkan-drivers)"
grep -q amd target/gpu/nvk/vulkan-drivers || { echo "STOP: AMD driver missing"; grep "is not built" $T/logs/nvk.txt; exit 2; }
stage 4 boot target/debug/xtask boot build --release
grep -aq org.stela.Stela.install target/boot/x86_64-unknown-uefi/release/stela-deploy.efi || { echo "STOP: Stela.app is not in the boot file"; exit 2; }
ls -la target/boot/x86_64-unknown-uefi/release/stela-deploy.efi
