use super::*;

fn display(f: impl FnOnce(&mut Display)) -> Look {
    let mut d = Display::default();
    f(&mut d);
    Look::of(&d)
}

#[test]
fn realtime_and_path_traced_draw_lit_and_solid() {
    let look = display(|_| {});
    assert!(look.studio.is_some_and(|s| !s.rich));
    assert_eq!(Look { studio: None, ..look }, Look::default());
    assert_eq!(display(|d| d.view_mode = ViewMode::Pathtraced).shading, Shading::Lit);
    assert_eq!(display(|_| {}).uniform(), [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn matcap_carries_its_style_and_tint() {
    let l = display(|d| {
        d.view_mode = ViewMode::Matcap;
        d.matcap = Matcap::Metal;
        d.matcap_tint = true;
    });
    assert_eq!(l.shading, Shading::Matcap { style: Matcap::Metal, tint: true });
    assert_eq!(l.uniform(), [1.0, 2.0, 1.0, 1.0]);
    let plain = display(|d| d.view_mode = ViewMode::Matcap);
    assert_eq!(plain.uniform()[1..3], [0.0, 0.0]);
}

#[test]
fn xray_blends_at_fundacad_1s_opacity() {
    let l = display(|d| d.xray = true);
    assert_eq!(l.faces, Faces::SeeThrough(XRAY_OPACITY));
    assert!(l.blended() && !l.wire());
    assert_eq!(l.uniform()[3], 0.35);
}

#[test]
fn wireframe_hides_the_faces_and_wins_over_xray() {
    for xray in [false, true] {
        let l = display(|d| {
            d.wireframe = true;
            d.xray = xray;
        });
        assert_eq!(l.faces, Faces::Hidden);
        assert!(l.blended() && l.wire());
        assert_eq!(l.uniform()[3], 0.0);
    }
}

#[test]
fn modes_combine_with_matcap() {
    let l = display(|d| {
        d.view_mode = ViewMode::Matcap;
        d.matcap = Matcap::Wax;
        d.xray = true;
    });
    assert_eq!(l.uniform(), [1.0, 3.0, 0.0, 0.35]);
}

#[test]
fn the_wire_colour_is_linearised() {
    let [r, g, b, a] = linear(EDGE_WIRE, 1.0);
    assert!((r - 0.552).abs() < 0.005 && (g - 0.617).abs() < 0.005 && (b - 0.694).abs() < 0.005, "{r} {g} {b}");
    assert_eq!(a, 1.0);
    assert_eq!(linear(0xffffff, 0.5), [1.0, 1.0, 1.0, 0.5]);
    assert_eq!(linear(0, 1.0)[0], 0.0);
}

#[test]
fn a_faint_edge_is_its_colour_most_of_the_way_to_grey() {
    let (idle, grey, f) = (linear(EDGE_IDLE, 1.0), linear(0x76808a, 1.0), faint(EDGE_IDLE));
    for i in 0..3 {
        assert!((f[i] - (idle[i] * 0.4 + grey[i] * 0.6)).abs() < 1e-6);
        assert!(f[i] > idle[i] && f[i] < grey[i]);
    }
    assert_eq!(f[3], 1.0);
}

#[test]
fn only_solid_lit_bodies_take_the_studio_light() {
    use crate::viewport::studio::{Ground, Workspace};
    let mut d = Display::default();
    let model = Look::of(&d).studio.expect("the model view shows the materials too");
    assert!(!model.rich && !model.floor && !model.behind);
    d.workspace = Workspace::Render;
    d.studio.shadows = true;
    d.studio.ground = Ground::Shadow;
    let s = Look::of(&d).studio.expect("render lights the bodies");
    assert!(s.shadows && s.floor && s.rich);
    assert_eq!(s.room, d.trace.room);
    let pano = crate::viewport::panorama::PanoLook { id: 1, turn: 30.0, exposure: 1.0 };
    (d.trace.pano, d.trace.behind, d.trace.turn) = (Some(pano), true, 75.0);
    let render = Look::of(&d).studio.unwrap();
    d.workspace = Workspace::Model;
    let model = Look::of(&d).studio.unwrap();
    assert_eq!((model.room, model.pano, model.turn, model.behind), (render.room, Some(pano), 75.0, true));
    d.workspace = Workspace::Render;
    for off in [
        |d: &mut Display| d.xray = true,
        |d: &mut Display| d.wireframe = true,
        |d: &mut Display| d.zebra = true,
        |d: &mut Display| d.view_mode = crate::viewport::display::ViewMode::Matcap,
    ] {
        let mut e = d.clone();
        off(&mut e);
        assert_eq!(Look::of(&e).studio, None);
    }
}

#[test]
fn printed_look_carries_the_layer_height_only_when_lit_and_solid() {
    let on = |d: &mut Display| {
        d.studio.printed = true;
        d.studio.layer_height = 0.28;
    };
    assert_eq!(display(on).print(-3.0), [0.28, -3.0, PRINT_LINE_WIDTH, 0.0]);
    assert_eq!(display(|_| {}).printed, 0.0);
    assert_eq!(
        display(|d| {
            on(d);
            d.zebra = true;
        })
        .printed,
        0.0
    );
    assert_eq!(
        display(|d| {
            on(d);
            d.xray = true;
        })
        .printed,
        0.0
    );
    assert_eq!(
        display(|d| {
            on(d);
            d.view_mode = ViewMode::Matcap;
        })
        .printed,
        0.0
    );
}

#[test]
fn zebra_stripes_reach_the_shader_with_their_direction_and_width() {
    use crate::viewport::{StripeDirection, Stripes};
    let at = |direction, width| {
        display(|d| {
            d.zebra = true;
            d.stripes = Stripes { direction, width };
        })
        .light()[1]
    };
    assert_eq!(display(|d| d.stripes.width = 5).light()[1], 0.0, "off whatever the stripes are set to");
    assert_eq!(StripeDirection::ALL.map(|d| at(d, 3)), [3.0, 13.0, 23.0]);
    assert_eq!([0, 1, 5, 200].map(|w| at(StripeDirection::Vertical, w)), [11.0, 11.0, 15.0, 15.0]);
}

#[test]
fn the_model_workspace_keeps_a_brightness_floor_the_render_look_does_not() {
    use crate::viewport::studio::Workspace;
    let at = |workspace, matcap: bool, b: f32| {
        display(|d| {
            d.workspace = workspace;
            d.studio.brightness = b;
            d.body_colors = true;
            if matcap {
                d.view_mode = ViewMode::Matcap;
            }
        })
        .light()
    };
    let model = [0.0, 0.13, 0.39, 0.4, 1.37].map(|b| at(Workspace::Model, false, b));
    assert_eq!(
        model,
        [[0.4, 0.0, 1.0, 0.0], [0.4, 0.0, 1.0, 0.0], [0.4, 0.0, 1.0, 0.0], [0.4, 0.0, 1.0, 0.0], [1.37, 0.0, 1.0, 0.0]]
    );
    assert_eq!(at(Workspace::Model, true, 0.13), [0.4, 0.0, 1.0, 0.0]);
    let render = [0.0, 0.13, 1.37].map(|b| at(Workspace::Render, false, b));
    assert_eq!(render, [[0.0, 0.0, 1.0, 0.0], [0.13, 0.0, 1.0, 0.0], [1.37, 0.0, 1.0, 0.0]]);
    assert_eq!(at(Workspace::Render, true, 0.0), [0.4, 0.0, 1.0, 0.0], "a matcap in Render is not the studio look");
}

#[test]
fn a_night_panorama_is_lifted_in_the_model_workspace_alone() {
    use crate::viewport::panorama::{hold, id_of, Pano, PanoLook};
    use crate::viewport::studio::Workspace;
    let sky = |name: &str, light: f32| {
        let id = id_of(name);
        hold(id, Pano { width: 8, height: 4, rgb: vec![[light; 3]; 32] });
        PanoLook { id, turn: 0.0, exposure: 1.0 }
    };
    let gain = |workspace, pano, brightness| {
        display(|d| (d.workspace, d.trace.pano, d.studio.brightness) = (workspace, Some(pano), brightness)).gain()
    };
    let (night, day) = (sky("looks night", 0.005), sky("looks day", 1.0));
    let lifted = gain(Workspace::Model, night, 1.0);
    assert!((lifted * 0.01 - PANO_FLOOR).abs() < 1e-3, "{lifted}");
    assert_eq!(gain(Workspace::Render, night, 1.0), 1.0);
    assert_eq!(gain(Workspace::Model, day, 1.0), 1.0, "a day sky looks as it does in Render");
    assert_eq!(gain(Workspace::Model, day, 0.2), 0.2);
}
