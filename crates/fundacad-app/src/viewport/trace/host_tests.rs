//! The host against a worker whose frames and kernels the test sets, as tests make no GPU device.

use std::sync::Arc;

use gpui::{size, DevicePixels};

use super::progress::Progress;
use super::worker::{worker, Frame};
use super::{avail, limits, Host, TracePrefs, View};
use crate::viewport::camera::Camera;
use crate::viewport::display::{Display, ViewMode};
use crate::viewport::material::{finish_of, Finish};
use crate::viewport::material_library::built_in;
use crate::viewport::scene::Scene;
use crate::viewport::Viewport;

const CAP: u32 = 300;

fn finish(id: &str) -> Finish {
    built_in(id).and_then(finish_of).unwrap()
}

/// Steps the host with one body's `worn` finish, Realtime while moving on, so only a wait for a kernel holds a picture.
fn update(host: &mut Host, worn: &str) {
    let (scene, camera) = (Scene::default(), Camera { yaw: 0.4, distance: 310.0, ..Camera::default() });
    let view = View {
        pathtraced: true,
        scene: &scene,
        props: &Default::default(),
        camera: &camera,
        prefs: TracePrefs { realtime_while_moving: true, ..TracePrefs::default() },
        brightness: 1.0,
        key: [0.36, 0.48, 0.8],
        background: [30, 34, 40],
        floor: false,
        placed: None,
        printed: 0.0,
        sectioned: false,
        xray: false,
        wireframe: false,
        sketch_open: false,
        dragging: false,
        size: size(DevicePixels(640), DevicePixels(400)),
        scale: 1.0,
        materials: vec![Some(finish(worn))],
        faces: Vec::new(),
        reliefs: Default::default(),
        nears: Default::default(),
        apart: Default::default(),
        flags: Vec::new(),
        lamps: Default::default(),
        limits: limits::Limits { sample_cap: CAP, trace_scale: 1.0, ..limits::Side::View.defaults() },
    };
    host.update(&view);
    // The view has long been at rest at the next step.
    (host.moved_at, host.edited_at) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
}

fn show(mark: u64, samples: u32) {
    let (width, height) = (640, 400);
    let pixels = vec![0; (width * height * 4) as usize];
    let seq = u64::from(samples) + mark * 1000;
    let frame = Frame { pixels, width, height, samples, mark, denoised: false, settled: false, seq };
    *worker().shared.frame.lock().unwrap() = Some(Arc::new(frame));
}

fn built(kernels: &[usize]) {
    worker().shared.status.lock().unwrap().kernels =
        (0..fundacad_tracer::KERNELS).map(|i| kernels.contains(&i)).collect();
}

fn at(samples: u32, preparing: bool) -> Option<Progress> {
    Some(Progress { samples, total: CAP, denoising: false, preparing })
}

/// A host showing a plain body at 40 samples, only the plain kernel built.
fn plain() -> Host {
    built(&[0]);
    show(0, 0);
    let mut host = Host::new(0);
    update(&mut host, "steel");
    update(&mut host, "steel");
    show(host.mark, 40);
    update(&mut host, "steel");
    assert_eq!((host.kernel, host.shown.on, host.progress()), (0, true, at(40, false)));
    host
}

#[test]
fn the_picture_stays_up_while_the_kernel_of_a_new_material_is_built() {
    // The worker and the tracer's state are one for the process, so the other tests must not see them change.
    const ALONE: &str = "FUNDA_TEST_TRACE_HOST";
    if std::env::var_os(ALONE).is_none() {
        let name = "viewport::trace::host_tests::the_picture_stays_up_while_the_kernel_of_a_new_material_is_built";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    avail::set(avail::Avail::Ready);

    let mut host = plain();
    let old = host.mark;
    // The count is read before the new scene is sent, so it follows one step later.
    update(&mut host, "glass-frosted");
    assert!(host.shown.on);
    update(&mut host, "glass-frosted");
    assert!(host.kernel != 0 && host.mark > old, "another kernel, a new picture");
    assert_eq!((host.shown.on, host.progress()), (true, at(0, true)));
    built(&[0, host.kernel]);
    update(&mut host, "glass-frosted");
    assert_eq!((host.shown.on, host.progress()), (true, at(0, true)), "built, but not a sample yet");
    show(host.mark, 3);
    update(&mut host, "glass-frosted");
    assert_eq!((host.shown.on, host.progress()), (true, at(3, false)));

    let mut host = plain();
    built(&[0, 1, 2, 3]);
    update(&mut host, "glass-frosted");
    update(&mut host, "glass-frosted");
    assert_eq!((host.shown.on, host.progress()), (false, at(0, false)), "a built kernel is not waited for");
    show(host.mark, 3);
    update(&mut host, "glass-frosted");
    assert_eq!((host.shown.on, host.progress()), (false, at(3, false)), "Realtime stands in while it is noise");

    // The first samples of the next look are in before the view is drawn again.
    let mut host = plain();
    built(&[0, 1, 2, 3]);
    update(&mut host, "glass-frosted");
    show(host.mark, 1);
    update(&mut host, "glass-frosted");
    assert!(!host.shown.on);
}

#[test]
fn only_a_refusal_for_good_is_saved_over_the_path_traced_choice() {
    const ALONE: &str = "FUNDA_TEST_TRACE_SAVED";
    if std::env::var_os(ALONE).is_none() {
        let name = "viewport::trace::host_tests::only_a_refusal_for_good_is_saved_over_the_path_traced_choice";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    let refused = |class| avail::Avail::Refused { class, storage: None, text: String::new() };
    let mut vp = Viewport::new();
    let mut dropped = |a: avail::Avail| {
        avail::set(avail::Avail::Probing);
        vp.win.display.pick(ViewMode::Pathtraced);
        vp.win.display.save();
        vp.trace_update();
        assert_eq!(vp.win.display.view_mode, ViewMode::Pathtraced);
        avail::set(a);
        vp.trace_update();
        assert_eq!(vp.win.display.view_mode, ViewMode::Realtime);
        let saved = Display::load().view_mode;
        // Another setting changed later saves them all.
        vp.win.display.save();
        assert_eq!(Display::load().view_mode, saved);
        vp.win.display.pick(ViewMode::Realtime);
        vp.win.display.save();
        assert_eq!(Display::load().view_mode, ViewMode::Realtime, "Realtime chosen over the one kept");
        saved
    };
    for a in [refused(None), refused(Some("warmup")), avail::Avail::Fault] {
        assert_eq!(dropped(a.clone()), ViewMode::Pathtraced, "{a:?}");
    }
    for class in ["noadapter", "cpu", "limits", "selfcheck"] {
        assert_eq!(dropped(refused(Some(class))), ViewMode::Realtime, "{class}");
    }
}

#[test]
fn only_a_refusal_drops_the_view_to_realtime() {
    const ALONE: &str = "FUNDA_TEST_TRACE_DROP";
    if std::env::var_os(ALONE).is_none() {
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "viewport::trace::host_tests::only_a_refusal_drops_the_view_to_realtime"])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    let mut host = Host::new(0);
    // As the viewport does: a drop leaves Path traced, and choosing it again starts a new tracer.
    let mut pathtraced = true;
    let mut dropped = |a: avail::Avail| {
        pathtraced |= a == avail::Avail::Probing;
        avail::set(a);
        host.watch_faults(pathtraced);
        let dropped = host.take_dropped();
        pathtraced &= !dropped;
        dropped
    };
    assert!(!dropped(avail::Avail::Ready));
    for a in [avail::Avail::Late, avail::Avail::StandIn, avail::Avail::Ready, avail::Avail::Preparing] {
        assert!(!dropped(a.clone()), "{a:?}");
    }
    let refused = avail::Avail::Refused { class: Some("warmup"), storage: None, text: String::new() };
    assert!(dropped(refused.clone()), "it had traced before");
    assert!(!dropped(refused.clone()), "once");
    assert!(!dropped(avail::Avail::Probing) && !dropped(avail::Avail::Preparing), "the new start may work");
    assert!(dropped(refused.clone()), "the new start was refused");
    assert!(!dropped(avail::Avail::Probing) && !dropped(avail::Avail::Ready));
    assert!(dropped(avail::Avail::Fault), "it stopped after two faults");
    assert!(!dropped(avail::Avail::Probing));
    assert!(dropped(refused), "a start refused after a fault");
}
