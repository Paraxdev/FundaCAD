// A `portable` build is also the engine, which answers `ping` with the build identity the CLI's engine does.
include!("../fundacad-engine/build_identity.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // CI stamps each published build with its own version, 2.0.0-indev.<run>, so the updater sees it as newer.
    println!("cargo:rerun-if-env-changed=FUNDACAD_VERSION");
    let version = std::env::var("FUNDACAD_VERSION").ok().filter(|v| !v.trim().is_empty());
    let version = version.unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=FUNDACAD_VERSION={}", version.trim());
    if std::env::var_os("CARGO_FEATURE_PORTABLE").is_some() {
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
