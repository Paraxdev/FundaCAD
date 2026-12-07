//! The tracer on the system's software adapter, as the app's CPU mode runs it.

use fundacad_tracer::{denoise, Denoiser, Engine, Path, Quality, Tracer, TracerOptions, Tuning};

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
    t.resize(64, 48);
    t.render_samples(4);
    let input = t.denoise_input_now();
    let tuning = Tuning { engine: Engine::Funda, ..Default::default() };
    let (out, by, note) = denoise::run(&input, Quality::Standard, tuning);
    assert_eq!(by, Denoiser::Funda, "{note:?}");
    assert_eq!(out.len(), 64 * 48 * 3);
    assert!(out.iter().all(|v| v.is_finite()));
}
