#!/usr/bin/env bash
# Builds the Android app of FundaCAD 2 as one APK for 64 bit ARM (Android 10 and later), on x86_64 Linux, no Gradle.
# Usage: build-apk.sh <work-dir>
# Runs build-engine.sh in the same folder first when <work-dir>/out/libfundacad_engine.so is missing, delete that file
# to build the engine again. Needs what build-engine.sh needs, a JDK from 11 on and zip. JOBS sets how many jobs run.
# The APK is signed with a key made here on the first run, for trials only. Keep <work-dir>/trial.keystore: Android
# takes an update only when the same key signed it.
set -euo pipefail

[ $# -eq 1 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
mkdir -p "$1"
work=$(realpath "$1")
triple=aarch64-linux-android
api=29
rust=1.100.1
[ -f "$work/out/libfundacad_engine.so" ] || bash "$here/build-engine.sh" "$work" app

# fetch <file> <sha256> <folder>
fetch() {
  [ ! -d "$work/$3" ] || return 0
  curl -fsSL -o "$work/$1" "https://dl.google.com/android/repository/$1"
  echo "$2  $work/$1" | sha256sum -c -
  rm -rf "$work/$3.part"
  unzip -q "$work/$1" -d "$work/$3.part"
  mv "$work/$3.part"/* "$work/$3"
  rm -r "$work/$1" "$work/$3.part"
}
# Google publishes only SHA-1, b0b6376977657e8ad9b969bacf4093601da2c6fb and 1f2e9478d6a7601425ceaa553311dc43191f103d.
# These are the SHA-256 of the same files.
fetch build-tools_r36_linux.zip 5d9ac77fb6ff43d9da518a337b4fcf8f9097113df531d99ccefe80ef7ce8250b build-tools-36
fetch platform-34-ext7_r03.zip 16fdb74c55e59ae3ef52def135aec713508467bd56d7dabcd8c9be31fa8b20f3 platform-34
tools=$work/build-tools-36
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
for symbol in ANativeActivity_onCreate Java_dev_fundacad_gpui_GpuiActivity_; do
  "$llvm/llvm-nm" -D --defined-only "$built" | grep "$symbol" > /dev/null || { echo "the library lacks $symbol" >&2; exit 1; }
done

apk=$work/apk
rm -rf "$apk"
mkdir -p "$apk/res/drawable" "$apk/lib/arm64-v8a" "$apk/classes" "$apk/gen"
"$llvm/llvm-strip" -o "$apk/lib/arm64-v8a/libfundacad_app.so" "$built"
cp "$work/out/libfundacad_engine.so" "$apk/lib/arm64-v8a/"
cp -r "$here/res/." "$apk/res/"
cp "$repo/crates/fundacad-app/assets/brand/icons/fundacad-512.png" "$apk/res/drawable/icon.png"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/fundacad-app/Cargo.toml" | head -1)
code=$(git -C "$repo" rev-list --count HEAD)
"$tools/aapt2" compile --dir "$apk/res" -o "$apk/res.zip"
"$tools/aapt2" link -I "$jar" --manifest "$here/AndroidManifest.xml" --version-name "$version" --version-code "$code" \
  -o "$apk/unsigned.apk" "$apk/res.zip"
find "$here/java" "$repo/third_party/gpui/gpui-pre-android/java" -name '*.java' > "$apk/sources"
javac -nowarn --release 11 -Xlint:-options -cp "$jar" -d "$apk/classes" @"$apk/sources"
find "$apk/classes" -name '*.class' > "$apk/compiled"
"$tools/d8" --release --min-api "$api" --lib "$jar" --output "$apk" @"$apk/compiled"
(cd "$apk" && zip -q -X unsigned.apk classes.dex lib/arm64-v8a/*.so)
"$tools/zipalign" -f -P 16 4 "$apk/unsigned.apk" "$apk/aligned.apk"

key=$work/trial.keystore
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias trial \
  -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=FundaCAD trial build" 2>/dev/null
out=$work/out/FundaCAD-$version-arm64.apk
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --min-sdk-version "$api" --out "$out" "$apk/aligned.apk"
rm -f "$out.idsig"

"$tools/apksigner" verify --verbose --min-sdk-version "$api" "$out"
"$tools/aapt2" dump badging "$out"
echo "$out: $(stat -c %s "$out") bytes, SHA-256 $(sha256sum "$out" | cut -d' ' -f1)"
