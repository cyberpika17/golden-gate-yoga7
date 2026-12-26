#!/bin/bash
# Recreates the build setup in the temp area from pinned, verified sources. usage: setup_build.sh sources|llvm
# If the saved copy exists, use restore_build.sh instead: it is much faster.
. "${YOGA_HOME:-$HOME/golden-gate}/tools/env.sh"
unset CARGO_TARGET_DIR CC CXX RUSTFLAGS
T=/tmp/claude-501; B=$T/boot-src; D="$G/tools/dl/gfx"; L=$T/setup-logs; mkdir -p $L
export CARGO_HOME=$T/cargo-home; mkdir -p $CARGO_HOME
fetch_sub() { ( set -e; N=$1; cd $B; PIN=$(git ls-files --stage third_party/$N | cut -d' ' -f2); URL=$(git config -f .gitmodules submodule.$N.url)
  cd third_party/$N; [ -e .git ] || git init -q --template= .
  git config core.autocrlf false; git config core.eol lf
  git remote get-url origin >/dev/null 2>&1 || git remote add origin "$URL"
  grep -v '^#' ../$N.sparse | grep -v '^$' | git sparse-checkout set --no-cone --stdin
  git cat-file -e "$PIN^{commit}" 2>/dev/null || git fetch -q --depth=1 --filter=blob:none origin "$PIN"
  git checkout -q -f -B stela "$PIN"
  if ls ../patches/$N/*.patch >/dev/null 2>&1; then git -c user.name=Stela -c user.email=stela@localhost am -q --3way --committer-date-is-author-date ../patches/$N/*.patch; fi
  echo "OK $N" ) > $L/$1.txt 2>&1; echo "$1 exit $?"; }
sources() {
  [ -d $B/.git ] || { git clone -q --branch v0.6.7 https://github.com/garvitsurana271/stambha $B 2>&1 | tail -2; }
  echo "stambha $(git -C $B describe --tags)"
  rsync -a --exclude .claude "$G/stambha-src/crates/" $B/crates/; cp "$G/stambha-src/xtask/src/gpu/clc.rs" $B/xtask/src/gpu/clc.rs
  for n in linux mesa llvm libdrm xnu; do fetch_sub $n & done
  ( PY="$D/python/python/bin/python3"; rm -rf $T/wheels; cp -R "$D/wheels" $T/wheels
    P="meson==1.11.2 ninja==1.13.2 pkgconf==2.5.1.post2 Mako==1.4.3 packaging==26.3 PyYAML==6.0.3"
    for v in $T/pytools $B/.tools/gpu/generators; do mkdir -p "$(dirname $v)"; "$PY" -m venv $v && $v/bin/python3 -m pip install -q --no-cache-dir --no-index --find-links $T/wheels --disable-pip-version-check $P || exit 1; done
    echo $P | tr ' ' '\n' > $B/.tools/gpu/generators/stela-pins
    mkdir -p $T/glslang $T/pkgbin; cp -R "$D/glslang/bin" $T/glslang/
    printf '#!/bin/sh\nexec "%s" "$@"\n' "$(find $T/pytools/lib -path '*pkgconf/.bin/pkgconf' | head -1)" > $T/pkgbin/pkgconf; chmod +x $T/pkgbin/pkgconf; $T/pkgbin/pkgconf --version ) > $L/python.txt 2>&1 &
  wait; echo "python tools: $(tail -1 $L/python.txt)"
  ( set -e; cd $B; R=$B/.tools/gpu/rust; cargo fetch --locked; (cd crates/stela-boot; cargo fetch --locked)
    CARGO_BUILD_JOBS=4 cargo install --locked --quiet --root $R bindgen-cli@0.73.2; CARGO_BUILD_JOBS=4 cargo install --locked --quiet --root $R cbindgen@0.29.4
    printf 'bindgen-cli@0.73.2\ncbindgen@0.29.4\n' > $R/stela-pins ) > $L/rust.txt 2>&1; echo "rust tools exit $?"
  python3 -I "$G/tools/scripts/record_series.py" 2>&1 | grep -v xcrun; }
llvm() { ( set -e; W=$T/llvm21; X=/Applications/Xcode.app/Contents/Developer; C=$X/Toolchains/XcodeDefault.xctoolchain/usr/bin; mkdir -p $W; cd $W
  echo "4633a23617fa31a3ea51242586ea7fb1da7140e426bd62fc164261fe036aa142  $D/llvm/llvm-project-21.1.8.src.tar.xz" | shasum -a 256 -c -
  [ -d src ] || { p=llvm-project-21.1.8.src; tar -xJf "$D/llvm/$p.tar.xz" $p/llvm $p/clang $p/cmake $p/lld $p/libunwind $p/third-party; mv $p src; }
  rm -rf $W/py; "$D/python/python/bin/python3" -m venv $W/py; $W/py/bin/python3 -m pip install -q --no-cache-dir --no-index --find-links "file://$W/wh" ninja 2>/dev/null || { mkdir -p $W/wh; cp "$D"/wheels/ninja* $W/wh/; $W/py/bin/python3 -m pip install -q --no-cache-dir --no-index --find-links $W/wh ninja; }
  export PATH=$W/py/bin:$PATH
  "$D/cmake/cmake-4.5.2-macos-universal/CMake.app/Contents/bin/cmake" -G Ninja -S src/llvm -B build2 -DCMAKE_C_COMPILER=$C/clang -DCMAKE_CXX_COMPILER=$C/clang++ -DCMAKE_ASM_COMPILER=$C/clang -DCMAKE_AR=$C/ar -DCMAKE_RANLIB=$C/ranlib -DCMAKE_OSX_SYSROOT=$X/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=$W/install -DLLVM_ENABLE_PROJECTS="clang;lld" -DLLVM_TARGETS_TO_BUILD="X86;AArch64" -DLLVM_LINK_LLVM_DYLIB=ON -DCLANG_LINK_CLANG_DYLIB=ON -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_DOCS=OFF -DCLANG_INCLUDE_TESTS=OFF -DCLANG_ENABLE_STATIC_ANALYZER=OFF -DLLVM_PARALLEL_LINK_JOBS=2 -DPython3_EXECUTABLE=$W/py/bin/python3 > configure.txt 2>&1
  ninja -C build2 -j 13 install > build.txt 2>&1; install/bin/clang --version | head -1 ); echo "llvm exit $?"; }
"$@"
