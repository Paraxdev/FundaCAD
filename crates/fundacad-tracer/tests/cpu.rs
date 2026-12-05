//! The tracer on the system's software adapter, as the app's CPU mode runs it.

use fundacad_tracer::{Path, Tracer, TracerOptions};

#[test]
fn a_software_adapter_traces_and_passes_the_self_check() {
    let t = match Tracer::new(TracerOptions { cpu: true, ..Default::default() }) {
        Ok(t) => t,
        Err(e) => {
            println!("skipped, no software adapter: {e}");
            return;
        }
    };
    assert!(t.on_cpu(), "{}", t.adapter());
    assert_eq!(t.path(), Path::Software);
    let c = t.self_check().expect("a self check");
    assert!(c.passed, "{} over {}", c.diff, c.threshold);
}
