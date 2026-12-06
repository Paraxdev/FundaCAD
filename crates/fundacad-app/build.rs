// A `portable` build is also the engine, which answers `ping` with the build identity the CLI's engine does.
include!("../fundacad-engine/build_identity.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
