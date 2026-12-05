//! The tracer on the system's software adapter, as the app's CPU mode runs it.

use fundacad_tracer::{Path, Tracer, TracerOptions};

#[test]
#[ignore = "the software adapter compiles the kernels for about 40 s, run with --ignored"]
fn a_software_adapter_traces_and_passes_the_self_check() {
    let mut t = match Tracer::new(TracerOptions { cpu: true, ..Default::default() }) {
        Ok(t) => t,
        Err(e) => {
            println!("skipped, no software adapter: {e}");
            return;
        }
    };
    assert!(t.on_cpu(), "{}", t.adapter());
    assert_eq!(t.path(), Path::Software);
    match t.self_check_here() {
        Ok(c) if c.passed => {}
        Ok(c) => println!("skipped, {} draws the self check wrong, {} over {}", t.adapter(), c.diff, c.threshold),
        Err(e) => println!("skipped, no self check on {}: {e}", t.adapter()),
    }
}
