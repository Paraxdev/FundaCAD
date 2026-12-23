use super::prefs::TracerPref;
use super::worker::{attempts, reason};
use fundacad_tracer::Refusal;

fn read(stored: &str) -> TracerPref {
    serde_json::from_str(&format!("\"{stored}\"")).unwrap()
}

#[test]
fn the_old_tracer_choices_read_as_the_new_ones() {
    assert_eq!(read("native"), TracerPref::Gpu);
    assert_eq!(read("webgpu"), TracerPref::Auto);
    assert_eq!(read("auto"), TracerPref::Auto);
    assert_eq!(read("cpu"), TracerPref::Cpu);
    assert_eq!(serde_json::to_string(&read("native")).unwrap(), "\"gpu\"");
    assert_eq!(serde_json::to_string(&read("webgpu")).unwrap(), "\"auto\"");
}

#[test]
fn the_segment_offers_auto_gpu_and_cpu_under_their_ids() {
    let ids = TracerPref::ALL.map(TracerPref::id);
    assert_eq!(ids, ["auto", "gpu", "cpu"]);
    for id in ids {
        assert_eq!(serde_json::to_string(&read(id)).unwrap(), format!("\"{id}\""));
        let key = format!("prefs.tracer.{id}");
        assert_ne!(crate::i18n::t(&key), key, "{key} has no text");
    }
}

#[test]
fn auto_tries_the_cpu_only_after_the_gpu() {
    assert_eq!(attempts(TracerPref::Auto), [false, true]);
    assert_eq!(attempts(TracerPref::Gpu), [false]);
    assert_eq!(attempts(TracerPref::Cpu), [true]);
}

#[test]
fn a_refused_auto_greys_the_mode_for_the_gpu_unless_only_software_was_found() {
    let limits = Refusal::Limits { name: "GPU".into(), storage: 8 };
    let cpu = Refusal::Cpu { name: "WARP".into() };
    assert_eq!(reason(vec![limits.clone(), Refusal::NoAdapter]), limits);
    assert_eq!(reason(vec![cpu.clone(), Refusal::Device("lost".into())]), Refusal::Device("lost".into()));
    assert_eq!(reason(vec![cpu.clone()]), cpu);
    assert_eq!(reason(vec![]), Refusal::NoAdapter);
}

#[test]
fn a_stored_aperture_reads_as_the_nearest_stop() {
    use super::prefs::aperture_of;
    assert_eq!(aperture_of(4.0), 4.0);
    assert_eq!(aperture_of(3.0), 2.8);
    assert_eq!(aperture_of(100.0), 22.0);
}

#[test]
fn a_rooms_turn_is_saved_and_read_back_within_one_turn() {
    use super::TracePrefs;
    TracePrefs { turn: 135.0, ..Default::default() }.save();
    assert_eq!(crate::settings::read::<f64>("envRotation"), Some(135.0));
    assert_eq!(TracePrefs::load().turn, 135.0);
    crate::settings::write("envRotation", &-90.0);
    assert_eq!(TracePrefs::load().turn, 270.0);
}
