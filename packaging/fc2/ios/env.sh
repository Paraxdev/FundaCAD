# Sourced by the scripts beside it with the word device or simulator, and with $work set. Sets $triple and $sdk and what
# cargo, cmake and Xcode's tools need to build for it.
case $1 in
  device) triple=aarch64-apple-ios sdk=iphoneos ;;
  simulator) triple=aarch64-apple-ios-sim sdk=iphonesimulator ;;
  *) echo "device or simulator, not $1" >&2; exit 2 ;;
esac
export RUSTUP_TOOLCHAIN=1.100.1 IPHONEOS_DEPLOYMENT_TARGET=15.0
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal -t "$triple" --no-self-update
# A cross build puts its kernel in <parent>/<triple>/OCCT.
export FUNDACAD_OCCT_ROOT=$work/kernel/OCCT
mkdir -p "$work/cmake"
# Left to itself cmake picks the device's SDK for the simulator too, and its test programs would want a signature.
cat > "$work/cmake/$triple.cmake" <<E
set(CMAKE_SYSTEM_NAME iOS)
set(CMAKE_SYSTEM_PROCESSOR arm64)
set(CMAKE_OSX_SYSROOT $sdk)
set(CMAKE_OSX_ARCHITECTURES arm64)
set(CMAKE_OSX_DEPLOYMENT_TARGET $IPHONEOS_DEPLOYMENT_TARGET)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
E
export "CMAKE_TOOLCHAIN_FILE_$(echo "$triple" | tr - _)=$work/cmake/$triple.cmake"
