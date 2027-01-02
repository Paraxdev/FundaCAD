use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use glam::Vec3;
use gpui::{point, px, AppContext as _, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::scene::tests::block;
use super::scene::Body;
use super::*;
use crate::commands::{self, Mode};
use crate::engine::Opened;
use crate::shell::tool_chrome::{self, ToolChrome};
use std::prelude::v1::test;

fn part(id: &str, min: Vec3, max: Vec3) -> Arc<Body> {
    Arc::new(Body { id: id.into(), ..block(min, max, "ex1") })
}

fn doc(v: serde_json::Value) -> Doc {
    v.as_object().unwrap().clone()
}

/// A sketch on a slanted plane off the origin.
fn sketched() -> Doc {
    doc(json!({"features": [{
        "id": "sketch1", "type": "sketch", "name": "Rib",
        "plane": {"origin": [4.5, -7.0, 3.25], "xdir": [0.8, 0.6, 0.0], "normal": [-0.36, 0.48, 0.8]},
        "entities": [{"id": "l1", "type": "line", "x1": 1.5, "y1": -2.0, "x2": 9.25, "y2": 4.0}],
        "constraints": [],
    }]}))
}

fn window(app: &mut TestAppContext) -> (&mut VisualTestContext, Entity<Viewport>) {
    let (cx, _overlay) = crate::overlay::test_window(app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    (cx, v)
}

fn load_stl(v: &mut Viewport, id: &str, shift: Vec3, cx: &mut Context<Viewport>) {
    let body = block(Vec3::new(3.5, -7.25, 1.5) + shift, Vec3::new(9.0, 4.0, 2.5) + shift, "ex1");
    v.load(|_| Ok(Opened::Stl(Body { id: id.into(), ..body })), cx).unwrap();
}

/// Sets everything a document can leave behind, as far as each part lets a test outside it.
fn use_all(v: &mut Viewport, cx: &mut Context<Viewport>) {
    let at = point(px(31.), px(47.));
    let old = part("old", Vec3::new(-12.0, 2.25, -4.0), Vec3::new(-6.5, 5.0, 8.75));
    v.built = vec![old.clone()];
    v.show(std::slice::from_ref(&old));
    v.radius = 77.0;
    v.hover_fade.set(Some((0, 2, false)), false);
    v.select_fade.t = 0.25;
    v.flat_pending = true;
    v.pre_sketch = Some((0.4, 0.3));
    v.unsettled = true;
    v.nav = Some(navigate::NavDrag::new(Nav::Orbit, at, MouseButton::Right));
    v.cube_pick = Some(view_override::CubePick { side: "top", missed: true });
    v.repick = true;
    v.touched = Some(at);
    v.material_aim = Some((0, 3));
    v.free_picks.insert("w".into(), "h".into());
    v.round_now = Some(round_now::RoundNow::blank("f1"));
    v.move_preview = Some(move_preview::MovePreview {
        feature: "m1".into(),
        bodies: vec!["old".into()],
        built: json!({"dx": 1.5}),
        now: json!({"dx": -4.0}),
        sent: vec![(3, json!({"dx": 2.0}))],
        dragging: true,
        ticks: 5,
    });
    v.ambient.computed = 4;
    v.issue_failed("f1", "gone");
    v.lost.push(crate::viewport::repick::Lost { feature: "f1".into(), at: [7.0, -4.0, 3.0], edge: true });
    v.undo.record(sketched(), Some("k".into()), None);
    v.message = Some("old message".into());
    v.said = Some("old said".into());
    v.hinted = true;
    v.rebuild_ms = Some(12.5);
    v.rebuilds.push_back("4 ms".into());
    v.build_seen = build_wait::BuildSeen { built: Some(8), stopped: 3, ..Default::default() };
    v.computing = Some(8);
    v.stop_asked = Some(9);
    v.light = Some("lamp".into());
    v.prop.id = Some("prop-1".into());
    v.key_aim = Some(Default::default());
    v.faces.builds = 6;
    v.stream = Some(stream::Stream {
        token: 1,
        revision: 2,
        pending: vec![old.clone()],
        building: 1,
        held: None,
        began: None,
        first_shown: true,
    });
    v.highlight = Some(("old".into(), 2));
    v.sketch = crate::sketch::Editor::open(&sketched(), "sketch1");
    let e = v.sketch.as_mut().unwrap();
    e.set_tool(crate::sketch::Tool::Circle);
    for (n, at) in [(1.5, 4.0), (8.0, -3.0)].into_iter().enumerate() {
        e.hover(at.into(), 100.0);
        if n == 0 {
            e.click_with(at.into(), 100.0, false);
        }
    }
    v.dropped = v.sketch.as_ref().and_then(|e| e.half()).map(|half| (half, sketched()));
    v.sketch_ui.picking = true;
    v.sketch_ui.armed = Some(crate::sketch::Tool::Line);
    v.sketch_project.filter = crate::sketch::project::Filter::default();
    v.sketch_chrome = true;
    v.profiles.hover = Some(("sketch1".into(), [1.5, -2.0, 0.5]));
    v.picking.hover_edge = Some((0, 1));
    v.picking.hover_plane = Some("XZ".into());
    v.dwell_timer = Some(cx.spawn(async |_, _| {}));
    let run = || ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]);
    v.tool = Some(run());
    v.unproved = Some(refusal::Unproved { run: run(), revision: 7, key: "k".into() });
    v.watch_value("f2".into(), 7, None);
    v.inspect.card = Some(inspecting::Card::Measure);
    v.inspect.isolate = Some(vec!["old".into()]);
    v.before_model = Some(Vec::new());
    v.blend_hot = true;
    v.carry.landing = Some((old.clone(), old));
    v.carry.armed = Some(super::placing::Carried {
        key: "panel".into(),
        label: "M4x12".into(),
        land: std::rc::Rc::new(|_, _, _| {}),
        part: None,
    });
    v.carry_on = Some(carry_on::CarryOn { tool: "extrude", land: carry_on::Land::Command });
    let (point, normal) = (Vec3::new(-6.5, 3.0, 2.0), Vec3::X);
    v.hover = Some((pick::Hit { body: 0, face: 1, point, normal }, Err("no depth".into())));
    let grip = Grip {
        feature: "ex1".into(),
        driver: crate::plastic::Driver::Field { feature: "ex1".into(), field: "distance".into() },
        start: 4.0,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Default::default(),
    };
    v.push = Some(Push {
        good: 0.0,
        why: None,
        grip: grip.clone(),
        body: "old".into(),
        axis: normal,
        anchor: point,
        grabbed: 1.5,
        value: 5.5,
        mesh_plane: 0.5,
        mask: vec![0.0, 1.0],
        mask_body: 0,
        lost: false,
        sent: vec![(3, 5.5)],
        shown: 3,
        released: false,
        before: sketched(),
        key: "push:ex1".into(),
        alt: Some(grip.clone()),
        faces: ("ex1".into(), "ex1".into()),
        snaps: Default::default(),
        snapped: None,
    });
    v.chip = Some(drag_chip::DragChip {
        key: "push:ex1".into(),
        before: sketched(),
        first: grip,
        alt: None,
        value: 5.5,
        flipped: false,
        at: point,
    });
    v.edge_len.use_some();
    v.picking.selection.picks = vec![crate::selection::Pick::Sketch { feature: "sketch1".into() }];
    v._wake = Some(cx.spawn(async |_, _| {}));
    v._demo = Some(cx.spawn(async |_, _| {}));
    v._refused = Some(cx.spawn(async |_, _| {}));
    v._said = Some(cx.spawn(async |_, _| {}));
}

/// Every per document field, with whether it is off its default. No `..` here: a field added to the view has to be named.
fn parts(v: &Viewport) -> Vec<(&'static str, bool)> {
    let Viewport {
        win: _,
        hover_fade,
        select_fade,
        scene: _,
        radius: _,
        fitted: _,
        flat_pending,
        pre_sketch,
        dropped,
        sketch_navigated,
        unsettled,
        nav,
        session: _,
        cube_pick,
        hover,
        repick,
        material_aim,
        material_told: _,
        push,
        next_pull,
        free_picks,
        move_preview,
        round_now,
        reach,
        chip,
        edge_len,
        ambient,
        issues,
        reported,
        lost,
        undo,
        message: _,
        said,
        unproved,
        valued,
        blend_fit,
        hinted,
        rebuild_ms,
        rebuilds,
        build_seen,
        computing,
        stop_asked,
        light,
        prop,
        light_drag,
        hole: _,
        key_aim,
        point_pick,
        curve_live,
        mechanism,
        freeform,
        freeform_landing,
        built,
        before_model,
        faces,
        stream,
        highlight,
        sketch,
        sketch_ui,
        sketch_project: _,
        sketch_text: _,
        sketch_chrome,
        profiles,
        datums,
        ref_images_state: _,
        env_state: _,
        stress: _,
        picking,
        dwell: _,
        dwell_timer,
        tool,
        gizmo: _,
        inspect,
        quick: _,
        blend,
        blend_hot,
        blend_ask,
        blend_handle: _,
        revolve: _,
        joint: _,
        drive,
        radial: _,
        pictures_from: _,
        carry,
        carry_on,
        import_colors: _,
        arriving: _,
        focus: _,
        right: _,
        touched,
        _wake: _,
        _demo,
        _refused,
        _said,
    } = v;
    let seen = build_wait::BuildSeen { opened: v.win.opened, ..Default::default() };
    [
        ("hover_fade", hover_fade.on.is_some() || hover_fade.off.is_some()),
        ("select_fade", select_fade.t != 1.0),
        ("flat_pending", *flat_pending),
        ("pre_sketch", pre_sketch.is_some()),
        ("dropped", dropped.is_some()),
        ("sketch_navigated", *sketch_navigated),
        ("unsettled", *unsettled),
        ("nav", nav.is_some()),
        ("cube_pick", cube_pick.is_some()),
        ("hover", hover.is_some()),
        ("repick", *repick),
        ("material_aim", material_aim.is_some()),
        ("push", push.is_some()),
        ("next_pull", next_pull.is_some()),
        ("free_picks", !free_picks.is_empty()),
        ("move_preview", move_preview.is_some()),
        ("round_now", round_now.is_some()),
        ("reach", reach.is_some()),
        ("chip", chip.is_some()),
        ("edge_len", edge_len.used()),
        ("ambient", ambient.computed != 0),
        ("issues", !issues.is_empty()),
        ("reported", !reported.failed.is_empty()),
        ("lost", !lost.is_empty()),
        ("undo", undo.open_key().is_some()),
        ("said", said.is_some()),
        ("unproved", unproved.is_some()),
        ("valued", valued.is_some()),
        ("blend_fit", blend_fit.is_some()),
        ("hinted", *hinted),
        ("rebuild_ms", rebuild_ms.is_some()),
        ("rebuilds", !rebuilds.is_empty()),
        ("build_seen", *build_seen != seen),
        ("computing", computing.is_some()),
        ("stop_asked", stop_asked.is_some()),
        ("light", light.is_some()),
        ("prop", prop.id.is_some()),
        ("light_drag", light_drag.is_some()),
        ("key_aim", key_aim.is_some()),
        ("point_pick", point_pick.is_some()),
        ("curve_live", curve_live.is_some()),
        ("mechanism", mechanism.is_some()),
        ("freeform", freeform.is_some()),
        ("freeform_landing", freeform_landing.is_some()),
        ("drive", drive.is_some()),
        ("built", !built.is_empty()),
        ("before_model", before_model.is_some()),
        ("faces", faces.builds != 0),
        ("stream", stream.is_some()),
        ("highlight", highlight.is_some()),
        ("sketch", sketch.is_some()),
        ("sketch_ui", sketch_ui.picking || sketch_ui.armed.is_some()),
        ("sketch_chrome", *sketch_chrome),
        ("profiles", profiles.hover.is_some() || !profiles.shown.is_empty()),
        ("datums", datums.mesh.is_some()),
        ("picking", picking.hover_edge.is_some() || picking.hover_plane.is_some()),
        ("selection", !picking.selection.picks.is_empty()),
        ("dwell_timer", dwell_timer.is_some()),
        ("tool", tool.is_some()),
        ("inspect", inspect.card.is_some() || inspect.isolate.is_some()),
        ("blend", blend.is_some()),
        ("blend_hot", *blend_hot),
        ("blend_ask", blend_ask.is_some()),
        ("carry", carry.landing.is_some() || carry.armed.is_some()),
        ("carry_on", carry_on.is_some()),
        ("touched", touched.is_some()),
        ("demo", _demo.is_some()),
        ("refused", _refused.is_some()),
        ("said_timer", _said.is_some()),
    ]
    .into()
}

fn left(v: &Viewport) -> Vec<&'static str> {
    parts(v).into_iter().filter_map(|(name, kept)| kept.then_some(name)).collect()
}

fn gone_soon<T>(what: &str, held: &Weak<T>) {
    let began = Instant::now();
    while held.strong_count() > 0 {
        assert!(began.elapsed() < Duration::from_secs(20), "{what} is still held");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_second_document_finds_nothing_of_the_first() {
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    let (first, before) = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            load_stl(v, "first", Vec3::ZERO, cx);
            let first = Arc::downgrade(&v.scene.bodies[0].source);
            assert_eq!(left(v), Vec::<&str>::new());
            use_all(v, cx);
            let private = [
                "sketch_navigated",
                "next_pull",
                "reach",
                "blend_fit",
                "light_drag",
                "point_pick",
                "curve_live",
                "mechanism",
                "freeform",
                "freeform_landing",
                "drive",
                "datums",
                "blend",
                "blend_ask",
            ];
            let unset: Vec<_> = parts(v).into_iter().filter(|(_, kept)| !kept).map(|(name, _)| name).collect();
            assert_eq!(unset, private, "the rest is set");
            commands::set_mode(cx, Mode::Sketch);
            tool_chrome::show(cx, ToolChrome::new("Move"));
            display::set_sketch_flat(true);
            v.win.display.workspace = studio::Workspace::Render;
            v.win.display.xray = true;
            (first, (v.win.opened, v.win.changes, v.scene.revision, v.picking.revision, v.win.scene_revision))
        })
    });
    cx.update(|_, cx| v.update(cx, |v, cx| load_stl(v, "second", Vec3::new(40.0, -3.5, 12.0), cx)));
    cx.update(|_, cx| {
        assert_eq!(commands::mode(cx), Mode::Model);
        assert!(tool_chrome::shown(cx).is_none());
        let v = v.read(cx);
        assert_eq!(left(v), Vec::<&str>::new());
        assert_eq!((v.message.as_deref(), v.said.as_deref()), (None, None));
        assert_eq!(v.scene.bodies.iter().map(|b| b.source.id.as_str()).collect::<Vec<_>>(), ["second"]);
        assert!(v.fitted && v.radius < 77.0);
        assert_eq!(v.win.display.workspace, studio::Workspace::Model);
        assert!(v.win.display.xray, "a view switch is the window's");
        assert_eq!(display::projection(), v.win.display.projection);
        assert_eq!((v.win.camera.yaw, v.win.camera.pitch), (0.4, 0.3), "the view from before the sketch");
        let now = (v.win.opened, v.win.changes, v.scene.revision, v.picking.revision, v.win.scene_revision);
        assert_eq!((now.0, now.1), (before.0 + 1, before.1 + 1));
        assert!(now.2 > before.2 && now.3 > before.3 && now.4 > before.4, "{before:?} then {now:?}");
    });
    gone_soon("the first document's body", &first);
}

#[test]
fn a_view_turned_in_the_sketch_stays_as_it_was_turned() {
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            load_stl(v, "first", Vec3::ZERO, cx);
            v.sketch = crate::sketch::Editor::open(&sketched(), "sketch1");
            (v.pre_sketch, v.sketch_navigated) = (Some((0.4, 0.3)), true);
            (v.win.camera.yaw, v.win.camera.pitch) = (-1.1, 0.7);
            load_stl(v, "second", Vec3::new(40.0, -3.5, 12.0), cx);
            assert_eq!((v.win.camera.yaw, v.win.camera.pitch), (-1.1, 0.7));
        })
    });
}

#[test]
fn a_document_that_does_not_open_leaves_the_shown_one_as_it_was() {
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            load_stl(v, "first", Vec3::ZERO, cx);
            use_all(v, cx);
            commands::set_mode(cx, Mode::Sketch);
            let before = (left(v), v.win.opened, v.win.changes, v.scene.revision);
            assert_eq!(v.load(|_| Err("no such file".into()), cx), Err("no such file".into()));
            assert_eq!((left(v), v.win.opened, v.win.changes, v.scene.revision), before);
            assert_eq!(v.message.as_deref(), Some("no such file"));
            assert_eq!(commands::mode(cx), Mode::Sketch);
        })
    });
}

#[test]
fn an_answer_for_a_closed_document_is_dropped() {
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    let asked = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            load_stl(v, "first", Vec3::ZERO, cx);
            v.win.opened
        })
    });
    let say = |cx: &mut VisualTestContext| {
        let this = v.downgrade();
        let mut cx = cx.to_async();
        Viewport::while_open(&this, asked, &mut cx, |v, _| v.said = Some("late".into()))
    };
    assert_eq!(say(cx), Some(()));
    assert_eq!(cx.read(|cx| v.read(cx).said.clone()).as_deref(), Some("late"));
    cx.update(|_, cx| v.update(cx, |v, cx| load_stl(v, "second", Vec3::ONE, cx)));
    assert_eq!(say(cx), None);
    assert_eq!(cx.read(|cx| v.read(cx).said.clone()), None);
}

/// A document runs in the engine process, which the app's CI job does not build.
fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

#[test]
fn a_new_document_ends_the_engine_and_the_sketch_of_the_last() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    let (client, blobs) = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.open_doc(sketched(), cx).unwrap();
            v.edit_sketch("sketch1", cx);
            assert!(v.sketching() && commands::mode(cx) == Mode::Sketch);
            let s = v.session.as_ref().unwrap();
            (Arc::downgrade(&s.client), s.blob_dir.clone())
        })
    });
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            use_all(v, cx);
            v.open_doc(doc(json!({"features": []})), cx).unwrap();
            assert_eq!(left(v), Vec::<&str>::new());
            assert_eq!(v.message.as_deref(), Some("building"));
            assert_eq!(v.doc(), Some(&doc(json!({"features": []}))));
            assert!(v.scene.bodies.is_empty() && !v.fitted && !v.win.motion.moving());
            assert_eq!(v.win.camera, Camera::default());
            assert_eq!(commands::mode(cx), Mode::Model);
        })
    });
    gone_soon("the last engine", &client);
    assert!(!blobs.exists());
}

fn private_mb() -> f64 {
    let ask = format!("(Get-Process -Id {}).PrivateMemorySize64", std::process::id());
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap() / 1048576.0
}

/// A finely cut plate of `side` squared cells off the origin, about 2.1M triangles at 1024.
fn sheet(side: u32) -> Body {
    let mut b = block(Vec3::ZERO, Vec3::ONE, "ex1");
    let row = side + 1;
    let at = |i: u32, j: u32| [i as f32 * 0.1 + 5.0, j as f32 * 0.1 - 9.0, (i as f32 * 0.3).sin() + j as f32 * 0.02];
    b.positions = (0..row).flat_map(|j| (0..row).flat_map(move |i| at(i, j))).collect();
    b.indices = (0..side)
        .flat_map(|j| (0..side).map(move |i| j * row + i))
        .flat_map(|v| [v, v + 1, v + row, v + 1, v + row + 1, v + row])
        .collect();
    b.normals = None;
    b.face_ids = vec![0; b.indices.len() / 3];
    b
}

#[test]
#[ignore = "measures memory over ten opens, run alone"]
fn memory_does_not_climb_with_each_open() {
    let mut app = TestAppContext::single();
    let (cx, v) = window(&mut app);
    let mut used = Vec::new();
    for _ in 0..10 {
        cx.update(|_, cx| v.update(cx, |v, cx| v.load(|_| Ok(Opened::Stl(sheet(1024))), cx).unwrap()));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_secs(3));
        used.push(private_mb().round());
    }
    println!("private MB after each open: {used:?}");
    assert!(used[9] < used[2] * 1.1, "{used:?}");
}
