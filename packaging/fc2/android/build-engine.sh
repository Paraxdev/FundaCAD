#!/usr/bin/env bash
# Builds fundacad-engine for 64 bit ARM Android (API 29 and later) from this checkout, on x86_64 Linux.
# Usage: build-engine.sh <work-dir> [app|static]...
#   app     the engine an APK carries, linked to the device's own libc
#   static  one file with no libraries, which runs under qemu-aarch64 without an Android system
# Both when none is named. Everything goes into <work-dir>: the NDK, a Rust toolchain, the kernel and the builds, about
# 13 GB. Needs rustup, cmake, make, unzip and curl. ANDROID_NDK_HOME takes an unpacked NDK instead of a download, JOBS
# sets how many jobs run at once, CPU a -march value such as armv8.2-a+dotprod+fp16, which goes into the file's name.
set -euo pipefail

[ $# -ge 1 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p}' "$0" >&2; exit 2; }
mkdir -p "$1"
work=$(realpath "$1"); shift
[ $# -gt 0 ] || set -- app static
repo=$(cd "$(dirname "$0")/../../.." && pwd)
triple=aarch64-linux-android
api=29
rust=1.100.1
ndk_name=android-ndk-r30
# Google publishes only the SHA-1, 5107f898313790e449e87eee2183d9a20602dee9. This is the SHA-256 of that same file.
ndk_sha256=753611f410d002cfcd3f3dc2ef49aad532089d3180b436c060a90bf0fcb64df2
cpu=${CPU:-armv8-a}
export CARGO_BUILD_JOBS=${JOBS:-$(nproc)}

ndk=${ANDROID_NDK_HOME:-$work/$ndk_name}
if [ ! -d "$ndk" ]; then
  curl -fsSL -o "$work/ndk.zip" "https://dl.google.com/android/repository/$ndk_name-linux.zip"
  echo "$ndk_sha256  $work/ndk.zip" | sha256sum -c -
  rm -rf "$work/ndk.part"
  unzip -q "$work/ndk.zip" -d "$work/ndk.part"
  mv "$work/ndk.part/$ndk_name" "$ndk"
  rm -r "$work/ndk.zip" "$work/ndk.part"
fi
llvm=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin

rustup=$(command -v rustup || echo "$HOME/.cargo/bin/rustup")
export RUSTUP_HOME=$work/rustup CARGO_HOME=$work/cargo
"$rustup" toolchain install "$rust" --profile minimal -t "$triple" --no-self-update
export PATH=$RUSTUP_HOME/toolchains/$rust-x86_64-unknown-linux-gnu/bin:$PATH
# A cargo or rustup proxy of the caller must not pick another toolchain.
unset RUSTC RUSTUP_TOOLCHAIN CARGO_ENCODED_RUSTFLAGS RUSTFLAGS

tools=$work/tools-$cpu
mkdir -p "$tools"
# The NDK's own file defaults to 32 bit ARM, and nothing passes it an ABI.
cat > "$tools/toolchain.cmake" <<T
set(ANDROID_ABI arm64-v8a)
set(ANDROID_PLATFORM android-$api)
set(ANDROID_STL c++_static)
include("$ndk/build/cmake/android.toolchain.cmake")
T
# The C++ library's static half leaves its ABI part to the linker line.
cat > "$tools/ld-app" <<T
#!/bin/sh
exec "$llvm/$triple$api-clang" "\$@" -lc++abi
T
# rustc switches to shared libraries before the last system ones, which a static program cannot have. The NDK's static
# libc brings a Rust library of its own, whose rust_eh_personality meets ours. Ours comes first and is the one taken.
# That libc also calls into clang's builtins, which rustc leaves out.
cat > "$tools/ld-static" <<T
#!/bin/bash
exec "$llvm/$triple$api-clang" -static "\${@/#-Wl,-Bdynamic/-Wl,-Bstatic}" -L"$tools" -lc++abi -Wl,--allow-multiple-definition \$("$llvm/$triple$api-clang" -print-libgcc-file-name)
T
chmod +x "$tools/ld-app" "$tools/ld-static"
# The NDK has no static liblog, the test program writes to stderr instead.
cat > "$tools/log.c" <<'T'
#include <stdarg.h>
#include <stdio.h>
int __android_log_write(int p, const char *tag, const char *text) { return fprintf(stderr, "%s: %s\n", tag, text); }
int __android_log_print(int p, const char *tag, const char *fmt, ...) {
  va_list a;
  va_start(a, fmt);
  int n = vfprintf(stderr, fmt, a);
  va_end(a);
  fputc('\n', stderr);
  return n;
}
T
"$llvm/$triple$api-clang" -O2 -c "$tools/log.c" -o "$tools/log.o"
rm -f "$tools/liblog.a"
"$llvm/llvm-ar" rcs "$tools/liblog.a" "$tools/log.o"

export CC_aarch64_linux_android=$llvm/$triple$api-clang
export CXX_aarch64_linux_android=$llvm/$triple$api-clang++
export AR_aarch64_linux_android=$llvm/llvm-ar
export RANLIB_aarch64_linux_android=$llvm/llvm-ranlib
export CFLAGS_aarch64_linux_android=-march=$cpu CXXFLAGS_aarch64_linux_android=-march=$cpu
export CXXSTDLIB_aarch64_linux_android=c++_static
export CMAKE_TOOLCHAIN_FILE_aarch64_linux_android=$tools/toolchain.cmake
# A cross build puts its kernel in <parent>/<triple>/OCCT.
export FUNDACAD_OCCT_ROOT=$work/kernel-$cpu/OCCT

cd "$repo"
for kind in "$@"; do
  case $kind in
    app) flags= ;;
    static) flags="-C target-feature=+crt-static" ;;
    *) echo "unknown kind $kind" >&2; exit 2 ;;
  esac
  case $cpu in *+dotprod*) flags="$flags -C target-feature=+v8.2a,+dotprod,+fp16" ;; esac
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$tools/ld-$kind
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS=$flags
  export CARGO_TARGET_DIR=$work/target-$kind-$cpu
  cargo build --locked --release --target "$triple" -p fundacad-cli
  # The kernel is installed by now, its build tree is 4 GB.
  rm -rf "$work/kernel-$cpu/$triple/OCCT/build"
  built=$CARGO_TARGET_DIR/$triple/release/fundacad-engine
  mkdir -p "$work/out"
  [ "$cpu" = armv8-a ] && suffix= || suffix=-$cpu
  # An app may run only files the installer unpacked from the APK, which must be named lib*.so.
  case $kind in app) out=$work/out/libfundacad_engine$suffix.so ;; static) out=$work/out/fundacad-engine-static$suffix ;; esac
  "$llvm/llvm-strip" -o "$out" "$built"
  echo "$kind: $(stat -c %s "$built") bytes, stripped $(stat -c %s "$out"), $out"
done
