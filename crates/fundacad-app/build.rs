// A `portable` or `one-process` build is also the engine, which answers `ping` with the build identity the CLI's engine does.
include!("../fundacad-engine/build_identity.rs");
include!("../fundacad-android-keys/link.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=VERSION");
    wrap_android_keys();
    // CI stamps each published build with its own version, so the updater sees it as newer: a Develop build is VERSION
    // with the run number in place of its last number.
    println!("cargo:rerun-if-env-changed=FUNDACAD_VERSION");
    let version = std::env::var("FUNDACAD_VERSION").ok().filter(|v| !v.trim().is_empty());
    let version = version.unwrap_or_else(|| include_str!("VERSION").into());
    println!("cargo:rustc-env=FUNDACAD_VERSION={}", version.trim());
    if ["PORTABLE", "ONE_PROCESS"].iter().any(|f| std::env::var_os(format!("CARGO_FEATURE_{f}")).is_some()) {
        emit_engine_build();
    }
    println!("cargo:rerun-if-changed=assets/brand/fundacad.rc");
    println!("cargo:rerun-if-changed=assets/brand/icons/fundacad.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(e) = embed_resource::compile("assets/brand/fundacad.rc", embed_resource::NONE).manifest_optional() {
        panic!("the app icon resource did not compile: {e}");
    }
}
