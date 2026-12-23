use gpui::TestAppContext;

use super::*;
use crate::prefs::render_mode;
use crate::viewport::display::{Display, Matcap, ViewMode};
use crate::viewport::renderer::Overlay;
use crate::viewport::studio::{Ground, Workspace};
use crate::viewport::Viewport;

fn render_display() -> Display {
    let mut d = Display::default();
    d.workspace = Workspace::Render;
    d.view_mode = ViewMode::Realtime;
    d.studio.shadows = true;
    d.studio.ground = Ground::Shadow;
    d.studio.printed = true;
    d.studio.layer_height = 0.28;
    d.trace.bloom = 0.65;
    d
}

#[test]
fn each_mode_maps_to_its_fc1_tier() {
    let tier = |m| {
        let p = of(m);
        (p.ratio_cap, p.shadows, p.floor, p.bloom_moving, p.studio, p.matcap, p.thin_edges, p.thin_edges_moving)
    };
    assert_eq!(tier(RenderMode::Normal), (2.0, true, true, true, true, true, false, false));
    assert_eq!(tier(RenderMode::Performance), (1.0, false, false, false, true, true, false, true));
    assert_eq!(tier(RenderMode::Potato), (0.5, false, false, false, false, false, true, true));
    let ui = |m| (of(m).frost, of(m).camera_flights, of(m).msaa);
    assert_eq!(
        [RenderMode::Normal, RenderMode::Performance, RenderMode::Potato].map(ui),
        [(true, true, true), (true, true, true), (false, false, false)]
    );
}

#[test]
fn the_ratio_caps_only_a_scale_above_it() {
    let r = |scale, m| of(m).ratio(scale);
    assert_eq!(r(1.25, RenderMode::Normal), 1.25);
    assert_eq!(r(2.0, RenderMode::Normal), 2.0);
    assert_eq!(r(3.0, RenderMode::Normal), 2.0);
    assert_eq!(r(0.75, RenderMode::Performance), 0.75);
    assert_eq!(r(1.0, RenderMode::Performance), 1.0);
    assert_eq!(r(1.5, RenderMode::Performance), 1.0);
    assert_eq!(r(0.4, RenderMode::Potato), 0.4);
    assert_eq!(r(1.0, RenderMode::Potato), 0.5);
    assert_eq!(r(2.5, RenderMode::Potato), 0.5);
}

#[test]
fn normal_keeps_the_whole_studio_look_still_and_moving() {
    let look = Look::of(&render_display());
    for moving in [false, true] {
        assert_eq!(of(RenderMode::Normal).look(look, moving), look);
        assert!(!of(RenderMode::Normal).thin_edges(moving));
    }
}

#[test]
fn performance_drops_shadows_and_floor_and_bloom_only_while_moving() {
    let look = Look::of(&render_display());
    let studio = look.studio.expect("the Render workspace lights solid lit bodies");
    let p = of(RenderMode::Performance);
    let low = super::super::studio_look::StudioLook {
        shadows: false,
        floor: false,
        refraction: super::super::refract::Refraction::Cheap,
        ..studio
    };
    assert_eq!(p.look(look, false), Look { studio: Some(low), ..look });
    assert_eq!(
        p.look(look, true),
        Look { studio: Some(super::super::studio_look::StudioLook { bloom: 0.0, ..low }), ..look }
    );
    assert_eq!((p.thin_edges(false), p.thin_edges(true)), (false, true));
}

#[test]
fn potato_draws_plain_lit_with_no_studio_or_printed_layers() {
    let lit = Look::of(&render_display());
    let mut matcap = render_display();
    matcap.view_mode = ViewMode::Matcap;
    matcap.matcap = Matcap::ALL[2];
    let matcap = Look::of(&matcap);
    assert!(matches!(matcap.shading, Shading::Matcap { .. }));
    let p = of(RenderMode::Potato);
    let plain = Look { shading: Shading::Lit, studio: None, printed: 0.0, ..lit };
    assert_eq!(p.look(lit, false), plain);
    assert_eq!(p.look(matcap, true), Look { shading: Shading::Lit, studio: None, printed: 0.0, ..matcap });
    assert_eq!((p.thin_edges(false), p.thin_edges(true)), (true, true));
}

#[test]
fn a_flight_snaps_with_reduced_motion_or_in_potato() {
    assert!(!flights_snap(false, RenderMode::Normal));
    assert!(!flights_snap(false, RenderMode::Performance));
    assert!(flights_snap(false, RenderMode::Potato));
    assert!(flights_snap(true, RenderMode::Normal));
}

#[test]
fn a_mode_change_lowers_the_next_frame_and_leaves_captures_full() {
    let app = TestAppContext::single();
    let mut vp = Viewport::new();
    vp.win.display = render_display();
    let full = Look::of(&vp.win.display);
    let frame = |vp: &Viewport| {
        let mut o = Overlay { look: Look::of(&vp.win.display), ..Default::default() };
        let p = vp.power_overlay(&mut o);
        (p.ratio(1.5), o.look.studio.map(|s| (s.shadows, s.floor, s.bloom)), o.thin_edges == 1.0, o.aliased)
    };
    app.update(|cx| render_mode::set(RenderMode::Normal, cx));
    assert_eq!(frame(&vp), (1.5, Some((true, true, 0.65)), false, false));
    app.update(|cx| render_mode::set(RenderMode::Performance, cx));
    assert_eq!(frame(&vp), (1.0, Some((false, false, 0.65)), false, false));
    let (mut cam, mut to) = (vp.win.camera.clone(), vp.win.camera.clone());
    to.yaw += 0.9;
    vp.win.motion.fly(&mut cam, to, false);
    assert!(vp.win.motion.moving());
    assert_eq!(frame(&vp), (1.0, Some((false, false, 0.0)), true, false));
    app.update(|cx| render_mode::set(RenderMode::Potato, cx));
    assert_eq!(frame(&vp), (0.5, None, true, true));

    let mut pickable = Overlay { look: full, edges_pickable: true, ..Default::default() };
    vp.power_overlay(&mut pickable);
    assert_eq!(pickable.thin_edges, 0.0, "edges a tool aims at stay wide");
    // Note: the key direction can come back a last bit off on Linux runners, so it is compared within a tolerance.
    let (mut now, mut was) = (Look::of(&vp.win.display), full);
    let keys = (now.studio.map(|s| s.key), was.studio.map(|s| s.key));
    if let (Some(a), Some(b)) = keys {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "the key light is untouched");
        for l in [&mut now, &mut was] {
            if let Some(s) = l.studio.as_mut() {
                s.key = [0.0; 3];
            }
        }
    }
    assert_eq!(now, was, "the look captures build is untouched");
    app.update(|cx| render_mode::set(RenderMode::Normal, cx));
    assert_eq!(frame(&vp), (1.5, Some((true, true, 0.65)), false, false));
}

#[test]
fn the_lowered_frame_fades_back_after_motion_rather_than_popping() {
    let p = of(RenderMode::Performance);
    assert!(p.lowers_moving() && !of(RenderMode::Normal).lowers_moving());
    let mut l = Lowered::default();
    let t0 = std::time::Instant::now();
    let frame = std::time::Duration::from_micros(16_667);
    assert!(!l.step(true, true, t0));
    assert_eq!(l.weight(), 1.0);
    let mut frames = 0;
    let mut last = 1.0;
    while l.step(false, true, t0 + frame * (frames + 1)) {
        assert!(l.weight() < last);
        last = l.weight();
        frames += 1;
    }
    assert_eq!(l.weight(), 0.0);
    assert!((7..11).contains(&frames), "{frames}");
    assert_eq!(p.thin_weight(0.5), 0.5);
    assert_eq!(of(RenderMode::Potato).thin_weight(0.0), 1.0);

    l.step(true, true, t0);
    assert!(!l.step(false, false, t0 + frame), "reduced motion comes back at once");
    assert_eq!(l.weight(), 0.0);
}
