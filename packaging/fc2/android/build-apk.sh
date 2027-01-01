#!/usr/bin/env bash
# Builds the Android app of FundaCAD 2 as one APK for 64 bit ARM (Android 10 and later), on x86_64 Linux, no Gradle.
# Usage: build-apk.sh <work-dir> [--unsigned]
# Runs build-engine.sh in the same folder first when <work-dir>/out/libfundacad_engine.so is missing, delete that file
# to build the engine again. Needs what build-engine.sh needs, a JDK from 11 on and zip. JOBS sets how many jobs run.
# sign-apk.sh signs it, with KEYSTORE when that is set, else with a trial key. --unsigned stops before that and leaves
# <work-dir>/out/android-unsigned.apk for a sign-apk.sh somewhere else, so no build step sees the key.
# FUNDACAD_VERSION sets the version. VERSION_CODE is the number Android compares, the count of commits unless set.
# Android takes only an APK with a higher one than the installed app has, so a checkout without its history needs it set.
set -euo pipefail

[ $# -eq 1 ] || [ "$#:${2:-}" = 2:--unsigned ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
if [ -z "${VERSION_CODE:-}" ] && [ "$(git -C "$repo" rev-parse --is-shallow-repository)" != false ]; then
  echo "this checkout has no full history to count, so the number would be too low. Set VERSION_CODE, or run git fetch --unshallow" >&2
  exit 2
fi
mkdir -p "$1"
work=$(realpath "$1")
triple=aarch64-linux-android
api=29
rust=1.100.1
[ -f "$work/out/libfundacad_engine.so" ] || bash "$here/build-engine.sh" "$work" app

. "$here/sdk.sh"
# Google publishes only SHA-1, 1f2e9478d6a7601425ceaa553311dc43191f103d. This is the SHA-256 of the same file.
fetch platform-34-ext7_r03.zip 16fdb74c55e59ae3ef52def135aec713508467bd56d7dabcd8c9be31fa8b20f3 platform-34
jar=$work/platform-34/android.jar

llvm=${ANDROID_NDK_HOME:-$work/android-ndk-r30}/toolchains/llvm/prebuilt/linux-x86_64/bin
export RUSTUP_HOME=$work/rustup CARGO_HOME=$work/cargo CARGO_BUILD_JOBS=${JOBS:-$(nproc)}
export PATH=$RUSTUP_HOME/toolchains/$rust-x86_64-unknown-linux-gnu/bin:$PATH
unset RUSTC RUSTUP_TOOLCHAIN CARGO_ENCODED_RUSTFLAGS RUSTFLAGS
export CC_aarch64_linux_android=$llvm/$triple$api-clang CXX_aarch64_linux_android=$llvm/$triple$api-clang++
export AR_aarch64_linux_android=$llvm/llvm-ar RANLIB_aarch64_linux_android=$llvm/llvm-ranlib
export CXXSTDLIB_aarch64_linux_android=c++_static
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$work/tools-armv8-a/ld-app
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$work/target-apk}
# Newer devices load memory in pages of 16 KB.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"

# Android loads an app as a library, every other system runs the same crate as a program, and cargo builds one crate root
# as both only when each build of it makes both. This turns the program into the library on the way to rustc.
cat > "$work/rustc-lib" <<'T'
#!/bin/bash
args=("$@")
if [[ " $* " == *" --crate-name fundacad_app "* ]]; then
  for i in "${!args[@]}"; do
    [ "${args[i]}" != --crate-type ] || [ "${args[i+1]}" != bin ] || args[i+1]=cdylib
  done
fi
exec "${args[@]}"
T
chmod +x "$work/rustc-lib"
(cd "$repo/crates/fundacad-app" && RUSTC_WORKSPACE_WRAPPER=$work/rustc-lib cargo build --locked --release --target "$triple" --bin fundacad-app)
# Cargo does not know of the library, so it stays in the build folder, and an earlier compiler's may lie beside it.
built=$(find "$CARGO_TARGET_DIR/$triple/release" -name 'libfundacad_app*.so' -printf '%T@ %p\n' | sort -rn | head -1 | cut -d' ' -f2-)
[ -n "$built" ] || { echo "no library came out" >&2; exit 1; }
# A library that is neither in the APK nor Android's own stops the app before its first line runs.
for lib in "$built" "$work/out/libfundacad_engine.so"; do
  other=$("$llvm/llvm-readelf" -d "$lib" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | grep -vxE 'lib(android|c|dl|log|m|vulkan|mediandk|EGL|GLESv2|jnigraphics)\.so' || true)
  [ -z "$other" ] || { echo "$lib needs $other, which Android does not have" >&2; exit 1; }
done
# Without the wrapped keys the app stops for good once 128 thread locals were used, see crates/fundacad-android-keys.
for lib in "$built" "$work/out/libfundacad_engine.so"; do
  if "$llvm/llvm-nm" -D "$lib" | grep -E ' U __(real|wrap)_pthread'; then echo "$lib lacks half of its key calls" >&2; exit 1; fi
done
engine=$work/target-app-armv8-a/$triple/release/fundacad-engine
if [ -f "$engine" ] && ! "$llvm/llvm-nm" "$engine" | grep ' __wrap_pthread_key_create$' > /dev/null; then
  echo "the engine lacks the wrapped keys, delete $work/out/libfundacad_engine.so and build again" >&2
  exit 1
fi
for symbol in ANativeActivity_onCreate Java_dev_fundacad_gpui_GpuiActivity_ __wrap_pthread_key_create; do
  "$llvm/llvm-nm" -D --defined-only "$built" | grep "$symbol" > /dev/null || { echo "the library lacks $symbol" >&2; exit 1; }
done

apk=$work/apk
rm -rf "$apk"
mkdir -p "$apk/res/drawable" "$apk/lib/arm64-v8a" "$apk/classes" "$apk/gen"
"$llvm/llvm-strip" -o "$apk/lib/arm64-v8a/libfundacad_app.so" "$built"
cp "$work/out/libfundacad_engine.so" "$apk/lib/arm64-v8a/"
cp -r "$here/res/." "$apk/res/"
cp "$repo/crates/fundacad-app/assets/brand/icons/fundacad-512.png" "$apk/res/drawable/icon.png"

version=${FUNDACAD_VERSION:-$(tr -d '[:space:]' < "$repo/crates/fundacad-app/VERSION")}
code=${VERSION_CODE:-$(git -C "$repo" rev-list --count HEAD)}
"$tools/aapt2" compile --dir "$apk/res" -o "$apk/res.zip"
"$tools/aapt2" link -I "$jar" --manifest "$here/AndroidManifest.xml" --version-name "$version" --version-code "$code" \
  -o "$apk/unsigned.apk" "$apk/res.zip"
find "$here/java" "$repo/third_party/gpui/gpui-pre-android/java" -name '*.java' > "$apk/sources"
javac -nowarn --release 11 -Xlint:-options -cp "$jar" -d "$apk/classes" @"$apk/sources"
find "$apk/classes" -name '*.class' > "$apk/compiled"
"$tools/d8" --release --min-api "$api" --lib "$jar" --output "$apk" @"$apk/compiled"
(cd "$apk" && zip -q -X unsigned.apk classes.dex lib/arm64-v8a/*.so)
"$tools/zipalign" -f -P 16 4 "$apk/unsigned.apk" "$work/out/android-unsigned.apk"
"$tools/aapt2" dump badging "$work/out/android-unsigned.apk"
[ $# -eq 1 ] || exit 0
bash "$here/sign-apk.sh" "$work" "$work/out/android-unsigned.apk" "$work/out/FundaCAD-$version-arm64.apk"
