//! The tracer on the system's software adapter, as the app's CPU mode runs it.

use fundacad_tracer::{denoise, Denoiser, Engine, Path, Quality, Tracer, TracerOptions, Tuning, CPU_WARM_LIMIT};

#[test]
#[ignore = "the software adapter compiles the kernels for over a minute, run with --ignored"]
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
    let took = t.warm_up(CPU_WARM_LIMIT).expect("the kernels compile");
    println!("{} compiled the kernels in {:.0} s", t.adapter(), took.as_secs_f64());
    let c = t.self_check_here().expect("the self check runs");
    assert!(c.passed, "{} draws the self check wrong, {} over {}", t.adapter(), c.diff, c.threshold);
    t.resize(64, 48);
    t.render_samples(4);
    let input = t.denoise_input_now();
    let tuning = Tuning { engine: Engine::Funda, ..Default::default() };
    let (out, by, note) = denoise::run(&input, Quality::Standard, tuning);
    assert_eq!(by, Denoiser::Funda, "{note:?}");
    assert_eq!(out.len(), 64 * 48 * 3);
    assert!(out.iter().all(|v| v.is_finite()));
}
