// A `portable` build is also the engine, which answers `ping` with the build identity the CLI's engine does.
include!("../fundacad-engine/build_identity.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_PORTABLE").is_some() {
        emit_engine_build();
    }
}
