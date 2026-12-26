use std::time::Instant;

use glam::{Vec2, Vec3};
use gpui::{Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, TestAppContext};
use serde_json::{json, Value};

use super::feel::{away, turned_box};
use super::{bench, round_of, Bench};
use crate::edgedrag::Treatment;
use crate::plastic::Shape;
use crate::viewport::display::ViewMode;
use crate::viewport::drag;
use crate::viewport::renderer::Renderer;
use crate::viewport::resolve::closest_on_triangle;
use crate::viewport::round_mesh::Base;
use crate::viewport::scene::SceneBody;
use crate::viewport::studio::Workspace;

/// The farthest a corner of `a` lies off the surface of `b`.
fn off(a: &SceneBody, b: &SceneBody) -> f32 {
    let tris: Vec<[Vec3; 3]> =
        b.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| b.vertices[t[k] as usize].position())).collect();
    let far = |p: Vec3| {
        tris.iter().map(|[x, y, z]| closest_on_triangle(p, *x, *y, *z).distance(p)).fold(f32::INFINITY, f32::min)
    };
    a.vertices.iter().map(|v| far(v.position())).fold(0.0, f32::max)
}

fn turned_bracket() -> Value {
    json!([
        {"id": "s1", "type": "sketch", "plane": "XY", "entities": [
            {"type": "line", "x1": 0, "y1": 0, "x2": 40, "y2": 0}, {"type": "line", "x1": 40, "y1": 0, "x2": 40, "y2": 12},
            {"type": "line", "x1": 40, "y1": 12, "x2": 12, "y2": 12}, {"type": "line", "x1": 12, "y1": 12, "x2": 12, "y2": 40},
            {"type": "line", "x1": 12, "y1": 40, "x2": 0, "y2": 40}, {"type": "line", "x1": 0, "y1": 40, "x2": 0, "y2": 0}]},
        {"id": "ex1", "type": "extrude", "sketch": "s1", "distance": 25, "operation": "new"},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 10}
    ])
}

/// Selectors for `edges` of the first body, which has to be sharp when they are taken.
fn picks(b: &mut Bench, edges: &[usize]) -> Vec<Value> {
    b.act(|v, _| {
        let body = &v.scene.bodies[0];
        let mid = |i: usize| (body.lines[i][0] + *body.lines[i].last().unwrap()) * 0.5;
        let one =
            |&i: &usize| json!({"kind": "edge", "by": "nearest", "point": mid(i).to_array(), "body": body.source.id});
        edges.iter().map(one).collect()
    })
}

/// The part with the edges `picks` in blend `kind` of `size`, as the engine builds it.
fn with_blend(b: &mut Bench, picks: &[Value], kind: Treatment, size: f64) {
    let f = json!({"id": "f1", "type": kind.kind(), kind.field(): size, "edges": picks});
    b.act(|v, cx| {
        v.edit(
            move |d| {
                let list = d["features"].as_array_mut().unwrap();
                list.retain(|f| f["id"] != "f1");
                list.push(f.clone());
                Ok(())
            },
            cx,
        )
        .unwrap();
    });
    b.built();
    assert_eq!(b.errors(), Vec::<String>::new());
}

/// Edges that share a corner with edge 0, itself the first.
fn at_one_corner(b: &mut Bench) -> Vec<usize> {
    b.act(|v, _| {
        let lines = &v.scene.bodies[0].lines;
        let p = lines[0][0];
        (0..lines.len()).filter(|&i| lines[i].iter().any(|q| q.distance(p) < 1e-3)).collect()
    })
}

#[gpui::test]
fn the_round_drawn_here_is_the_engines(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let three = at_one_corner(&mut b);
    assert_eq!(three.len(), 3);
    let sharp = |b: &mut Bench, edges: &[usize]| {
        b.act(|v, _| {
            let body = &v.scene.bodies[0];
            let lines: Vec<Vec<Vec3>> = edges.iter().map(|&i| body.lines[i].clone()).collect();
            Base::new(body, "f1", (Treatment::Fillet, 0.0), &lines).unwrap()
        })
    };
    for (edges, sizes) in [(&three[..1], &[1.0, 5.0, 10.0][..]), (&three[..2], &[1.0, 5.0]), (&three[..], &[1.0, 5.0])]
    {
        let base = sharp(&mut b, edges);
        let picks = picks(&mut b, edges);
        for kind in [Treatment::Fillet, Treatment::Chamfer] {
            for &size in sizes {
                with_blend(&mut b, &picks, kind, size);
                let ours = base.at(kind, size).unwrap();
                let (out, back, again) = b.act(|v, _| {
                    let theirs = &v.scene.bodies[0];
                    let again = Base::new(theirs, "f1", (kind, size), &[]).expect("read off the engine's own round");
                    let again = again.at(kind, size).unwrap();
                    (off(&ours, theirs), off(theirs, &ours), off(&again, theirs))
                });
                println!("{} edges {kind:?} {size}: {out:.4} {back:.4} {again:.4}", edges.len());
                // A draft bends 0.35 a facet (mesh/profile.rs DRAFT_ANG_TOL), so it lies this far off the true round.
                let draft = (size * (1.0 - (0.35f64 / 2.0).cos())) as f32;
                assert!(out.max(back).max(again) < draft, "{} {kind:?} {size}", edges.len());
            }
        }
        b.act(|v, cx| {
            v.edit(
                |d| {
                    d["features"].as_array_mut().unwrap().retain(|f| f["id"] != "f1");
                    Ok(())
                },
                cx,
            )
            .unwrap()
        });
        b.built();
    }
}

/// What stands on screen: whether it was made here, and the radius its round has.
fn shown(b: &mut Bench) -> (bool, Option<f32>) {
    b.act(|v, _| {
        let body = &v.scene.bodies[0];
        let faces = body.source.face_ids.iter().collect::<std::collections::BTreeSet<_>>();
        let radius = faces.into_iter().filter_map(|&f| {
            let at = body.vertices.iter().find(|v| v.face == f)?;
            match drag::shape(body, f, at.normal(), at.position()) {
                Shape::Round { radius, .. } => Some(radius),
                _ => None,
            }
        });
        (v.scene.covered(), radius.reduce(f32::max))
    })
}

fn radius(b: &mut Bench) -> f32 {
    let doc = b.doc();
    let f = doc["features"].as_array().unwrap().iter().find(|f| f["type"] == "fillet");
    f.map_or(0.0, |f| f["radius"].as_f64().unwrap() as f32)
}

fn moved(position: Point<Pixels>) -> MouseMoveEvent {
    MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::none() }
}

/// Drags from `at` along `dir` to each of `steps` px and checks every frame on the way, builds of older sizes included.
fn drags(b: &mut Bench, at: Point<Pixels>, dir: Vec2, steps: &[f32]) {
    b.act(|v, _| v.scene.bodies[0].warm_sharpness());
    b.down(at);
    let mut here = 0;
    for px in steps {
        let to = moved(away(at, dir * *px));
        b.act(|v, cx| v.mouse_move(&to, cx));
        assert!(b.act(|v, _| v.blend.is_some() || v.push.is_some()), "the drag was not taken");
        for _ in 0..12 {
            let want = radius(b);
            if want > 0.0 {
                let (ours, got) = shown(b);
                let got = got.expect("never the start shape");
                assert!((got - want).abs() < 0.01 * want + 0.01, "{got} on screen for {want} at {px} px");
                here += usize::from(ours);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            b.act(|v, cx| v.drain(cx));
        }
    }
    assert!(here >= steps.len() / 2, "drawn here in only {here} frames");
}

#[gpui::test]
fn a_new_round_shows_its_size_in_every_frame_of_a_drag(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let (at, along) = b.edge_spot();
    b.act(|v, _| v.scene.bodies[0].warm_sharpness());
    b.down(at);
    b.to(away(at, along.perp() * 20.0));
    let way = if b.act(|v, _| v.blend.as_ref().unwrap().signed()) > 0.0 { along.perp() } else { -along.perp() };
    b.cx.simulate_keystrokes("escape");
    b.drop_at(at);
    b.built();
    drags(&mut b, at, way, &[20.0, 30.0, 45.0, 25.0, 60.0, 61.0, 15.0]);
    b.drop_at(away(at, way * 15.0));
    let want = radius(&mut b);
    assert!((shown(&mut b).1.unwrap() - want).abs() < 0.01 * want + 0.01, "let go, still there");
    b.built();
    assert!(!shown(&mut b).0, "the engine's own took over");
    assert!(b.act(|v, _| v.round_now.is_none()));
    assert_eq!(b.errors(), Vec::<String>::new());
}

fn with_round() -> Value {
    let mut f = turned_box();
    f.as_array_mut().unwrap().insert(
        1,
        json!({"id": "f1", "type": "fillet", "radius": 3, "edges": [
            {"kind": "edge", "by": "nearest", "point": [15, -12, 0], "body": "body1"}]}),
    );
    f
}

#[gpui::test]
fn a_round_that_is_there_grows_and_shrinks_in_every_frame(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, with_round()) else { return };
    let s = b.find(round_of(3.0, false));
    let dir = b.act(|v, _| {
        let d = v.to_screen(s.point - s.normal).unwrap() - v.to_screen(s.point).unwrap();
        Vec2::new(d.x.as_f32(), d.y.as_f32()).normalize_or(Vec2::X)
    });
    drags(&mut b, s.at, dir, &[6.0, 12.0, 20.0, 9.0, -4.0, -8.0, 14.0]);
    b.cx.simulate_keystrokes("escape");
    b.drop_at(s.at);
    b.built();
    assert_eq!(radius(&mut b), 3.0);
    let (ours, got) = shown(&mut b);
    assert!(!ours && (got.unwrap() - 3.0).abs() < 0.02, "Esc puts the engine's 3 mm back");
}

/// Adds `kind` of 3 mm on `picks` as the tool does and gives where its arrow is held and the way it points.
fn arrow(b: &mut Bench, picks: &[Value], kind: Treatment) -> (Point<Pixels>, Vec2) {
    let f = json!({"id": "f1", "type": kind.kind(), kind.field(): 3, "edges": picks});
    b.act(|v, cx| {
        let add = move |d: &mut crate::tools::Doc| crate::tools::insert(d, f.clone());
        v.begin_tool("Fillet".into(), "Add Fillet".into(), "f1".into(), Vec::new(), add, cx).unwrap();
    });
    b.built();
    held_at(b)
}

/// Where the arrow is held and the way it points.
fn held_at(b: &mut Bench) -> (Point<Pixels>, Vec2) {
    let at = b.act(|v, _| {
        let f = v.blend_handle_frame().expect("the arrow is up");
        v.handle_px(f.anchor, f.axis()).unwrap()
    });
    let grip = at.0.lerp(at.1, 0.8);
    (b.act(|v, _| v.win.bounds.origin) + gpui::point(gpui::px(grip.x), gpui::px(grip.y)), (at.1 - at.0).normalize())
}

#[gpui::test]
fn the_tools_arrow_draws_the_round_and_the_chamfer_at_each_move(app: &mut TestAppContext) {
    for kind in [Treatment::Fillet, Treatment::Chamfer] {
        let Some(mut b) = bench(app, turned_box()) else { return };
        let picks = picks(&mut b, &[0]);
        let (at, dir) = arrow(&mut b, &picks, kind);
        b.down(at);
        for px in [8.0, 14.0, 30.0, 11.0, -6.0] {
            let covered = b.act(|v, cx| {
                v.blend_handle_move(away(at, dir * px), false, cx);
                (v.scene.covered(), v.round_drawn(), v.engine_behind())
            });
            assert_eq!(covered, (true, true, true), "{kind:?} at {px}");
            let size = b.feature("f1")[kind.field()].as_f64().unwrap();
            let ours = b.act(|v, _| v.scene.bodies[0].source.clone());
            b.built();
            assert!(b.act(|v, _| !v.scene.covered() && !v.round_drawn()), "{kind:?}: the engine's");
            let gap = b.act(|v, _| off(&SceneBody::new(ours), &v.scene.bodies[0]));
            assert!(gap < 0.01, "{kind:?} {size}: {gap} apart");
        }
        // The path traced view keeps the engine's preview.
        b.act(|v, cx| {
            v.win.display.view_mode = ViewMode::Pathtraced;
            v.blend_handle_move(away(at, dir * 20.0), false, cx);
            assert!(v.engine_behind());
            assert!(!v.scene.covered() && v.round_now.is_none(), "{kind:?}");
            v.win.display.view_mode = ViewMode::Realtime;
        });
        b.built();
        b.drop_at(at);
        b.built();
    }
}

#[gpui::test]
fn a_size_the_engine_refuses_leaves_the_last_round_up(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, with_round()) else { return };
    let s = b.find(round_of(3.0, false));
    b.down(s.at);
    b.to(away(s.at, Vec2::new(5.0, 0.0)));
    b.act(|v, cx| v.set_value(6.0, cx));
    b.built();
    b.act(|v, cx| v.set_value(80.0, cx));
    let held = |b: &mut Bench, when: &str| {
        let got = shown(b).1.unwrap_or_else(|| panic!("the start shape {when}"));
        assert!((got - 6.0).abs() < 0.05, "{got} {when}");
    };
    held(&mut b, "before the answer");
    b.built();
    assert_ne!(b.errors(), Vec::<String>::new());
    held(&mut b, "after the refusal");
    b.act(|v, cx| v.set_value(90.0, cx));
    held(&mut b, "past the refused size");
    b.act(|v, cx| v.set_value(5.0, cx));
    let got = shown(&mut b).1.unwrap();
    assert!((got - 5.0).abs() < 0.05, "{got} back in reach");
    b.drop_at(s.at);
    b.built();
}

/// A 100 hole plate, turned off the origin.
fn plate() -> Value {
    let holes =
        (0..100).map(|i| json!({"type": "circle", "x": 12 * (i % 10) - 54, "y": 12 * (i / 10) - 54, "radius": 3}));
    let holes = holes.collect::<Vec<_>>();
    json!([
        {"id": "bx", "type": "box", "length": 128, "width": 128, "height": 8},
        {"id": "s1", "type": "sketch", "plane": "XY", "entities": holes},
        {"id": "ex1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "cut"},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 10}
    ])
}

#[gpui::test]
fn a_rim_the_app_cannot_round_keeps_the_engines_last_shape(app: &mut TestAppContext) {
    let part = json!([
        {"id": "cy", "type": "cylinder", "radius": 12, "height": 20},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0},
        {"id": "f1", "type": "fillet", "radius": 2, "edges": [
            {"kind": "edge", "by": "nearest", "point": [7, -4, 40], "body": "body1"}]}
    ]);
    let Some(mut b) = bench(app, part) else { return };
    assert_eq!(b.errors(), Vec::<String>::new());
    let own = |b: &mut Bench| {
        b.act(|v, _| {
            let body = &v.scene.bodies[0];
            body.vertices
                .iter()
                .any(|p| matches!(drag::shape(body, p.face, p.normal(), p.position()), Shape::Curved { .. }))
        })
    };
    assert!(own(&mut b));
    let s = b.find(|s| matches!(s.shape, Shape::Curved { .. }));
    b.down(s.at);
    b.to(away(s.at, Vec2::new(5.0, 0.0)));
    if b.act(|v, _| v.push.is_none()) {
        panic!("the round was not taken");
    }
    for size in [3.0, 4.5, 80.0, 90.0] {
        b.act(|v, cx| v.set_value(size, cx));
        for _ in 0..40 {
            assert!(own(&mut b), "a frame with the bare rim at {size}");
            std::thread::sleep(std::time::Duration::from_millis(5));
            b.act(|v, cx| v.drain(cx));
        }
        b.built();
        assert!(own(&mut b), "the rim's round is gone at {size}");
        assert!(size > 10.0 || !shown(&mut b).0, "nothing is made here");
    }
    b.drop_at(s.at);
    b.built();
}

#[gpui::test]
#[ignore = "prints the time the app's own round takes per pointer event"]
fn the_cost_of_the_round_drawn_here(app: &mut TestAppContext) {
    for (name, part) in [("box", turned_box()), ("bracket", turned_bracket()), ("100 hole plate", plate())] {
        let Some(mut b) = bench(app, part) else { return };
        assert_eq!(b.errors(), Vec::<String>::new());
        b.look(Vec3::new(0.5, 0.6, 0.7));
        // The longest line, on the plate one of its outline.
        let longest = b.act(|v, _| {
            let lines = &v.scene.bodies[0].lines;
            let long = |i: &usize| lines[*i][0].distance(lines[*i][lines[*i].len() - 1]);
            (0..lines.len()).max_by(|a, b| long(a).total_cmp(&long(b))).unwrap()
        });
        let picks = picks(&mut b, &[longest]);
        let (at, dir) = arrow(&mut b, &picks, Treatment::Fillet);
        let press = b.act(|v, cx| {
            let t = Instant::now();
            assert!(v.blend_handle_press(at, cx));
            t.elapsed().as_secs_f64() * 1e3
        });
        let mut took: Vec<f64> = (1..=60)
            .map(|i| {
                let to = away(at, dir * (i as f32 * 0.2));
                b.act(|v, cx| {
                    let t = Instant::now();
                    v.blend_handle_move(to, false, cx);
                    t.elapsed().as_secs_f64() * 1e3
                })
            })
            .collect();
        let made = b.act(|v, _| {
            let r = v.scene.covered();
            let t = Instant::now();
            for _ in 0..20 {
                v.round_sync();
            }
            (r, t.elapsed().as_secs_f64() * 50.0, v.scene.triangles())
        });
        assert!(made.0, "{name}: drawn here");
        took.sort_by(f64::total_cmp);
        println!(
            "{name}: press {press:.2} ms, middle {:.2}, worst {:.2}, round alone {:.2} ms, {} triangles",
            took[30], took[59], made.1, made.2
        );
        b.cx.simulate_keystrokes("escape");
        b.drop_at(at);
        b.built();
    }
}

/// One picture of the viewport as it stands, as rgb rows of `side` px.
fn still(b: &mut Bench, r: &mut Renderer, side: u32) -> image::RgbImage {
    let size = gpui::size(gpui::DevicePixels(side as i32), gpui::DevicePixels(side as i32));
    b.act(|v, _| {
        r.set_background(v.win.background);
        crate::viewport::clip::set_content(&v.scene, None);
        let (lo, hi) = v.scene.aabb().unwrap();
        let mut cam = v.win.camera.clone();
        cam.fit_box(lo, hi, 1.0);
        let over = v.overlay(0x3b82f6);
        for _ in 0..500 {
            let got = r.picture(&v.scene, &cam, &over, size);
            if !r.env_pending() && !r.uploading() {
                let bytes = got.read().expect("a picture");
                return image::RgbImage::from_fn(side, side, |x, y| {
                    let i = ((y * side + x) * 4) as usize;
                    image::Rgb([bytes[i], bytes[i + 1], bytes[i + 2]])
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the view never settled")
    })
}

fn dist(a: &[Vec3], b: &[Vec3]) -> f32 {
    let way = (b[b.len() - 1] - b[0]).normalize();
    (a[0] - b[0]).reject_from_normalized(way).length()
}

#[gpui::test]
#[ignore = "needs a GPU, writes pictures of a held drag beside the finished part into FUNDACAD_STILLS"]
fn stills_of_a_held_drag_beside_the_finished_part(app: &mut TestAppContext) {
    let into = std::path::PathBuf::from(std::env::var("FUNDACAD_STILLS").expect("a folder"));
    let Some(mut b) = bench(app, turned_box()) else { return };
    let mut r = crate::viewport::studio_build_tests::renderer();
    const SIDE: u32 = 420;
    for name in ["box", "corner", "outer", "inner", "chamfer"] {
        let part = if matches!(name, "outer" | "inner") { turned_bracket() } else { turned_box() };
        b.act(|v, cx| {
            v.open_doc(json!({"parameters": {}, "features": part}).as_object().unwrap().clone(), cx).unwrap()
        });
        b.built();
        let edges = match name {
            "corner" => at_one_corner(&mut b),
            "outer" | "inner" => {
                // The upright lines, told by where they stand on the drawing.
                let at = if name == "inner" { Vec2::splat(12.0) } else { Vec2::new(40.0, 12.0) };
                b.act(|v, _| {
                    let lines = &v.scene.bodies[0].lines;
                    let long = |l: &Vec<Vec3>| l[0].distance(l[l.len() - 1]);
                    let up = |l: &Vec<Vec3>| (long(l) - 25.0).abs() < 1e-2;
                    let origin = |l: &&Vec<Vec3>| {
                        lines.iter().filter(|m| long(m) > 39.0 && m.iter().any(|p| l.contains(p))).count()
                    };
                    // Only the upright at the drawing's origin touches four long lines.
                    let zero = lines.iter().filter(|l| up(l)).max_by_key(origin).unwrap();
                    let gap = at.length();
                    vec![lines.iter().position(|l| up(l) && (dist(l, zero) - gap).abs() < 0.01).unwrap()]
                })
            }
            _ => vec![0],
        };
        let kind = if name == "chamfer" { Treatment::Chamfer } else { Treatment::Fillet };
        let picks = picks(&mut b, &edges);
        let out = b.act(|v, _| {
            let body = &v.scene.bodies[0];
            let mid = |l: &[Vec3]| (l[0] + l[l.len() - 1]) * 0.5;
            let (lo, hi) = body.extent().unwrap();
            let here = edges.iter().map(|&i| mid(&body.lines[i])).sum::<Vec3>() / edges.len() as f32;
            // The inner edge is seen from the side its angle opens to, from the drawing's origin outward.
            let from = match name {
                "inner" => body
                    .lines
                    .iter()
                    .map(|l| mid(l))
                    .max_by(|a, b| {
                        let d = |p: &Vec3| (p.distance(here) - 288f32.sqrt()).abs();
                        d(b).total_cmp(&d(a))
                    })
                    .unwrap(),
                _ => (lo + hi) * 0.5,
            };
            ((here - from).normalize() + Vec3::new(0.1, 0.15, 0.3)).normalize()
        });
        let arrow = (kind == Treatment::Chamfer).then(|| {
            b.look(out);
            let (at, dir) = arrow(&mut b, &picks, kind);
            b.down(at);
            (at, dir)
        });
        let at = arrow.map_or_else(
            || {
                with_blend(&mut b, &picks, kind, 2.0);
                b.look(out);
                let at = b.find(round_of(2.0, name == "inner")).at;
                b.down(at);
                b.to(away(at, Vec2::new(8.0, 0.0)));
                b.built();
                at
            },
            |(at, _)| at,
        );
        let looks: [(ViewMode, Workspace, [u8; 3]); 4] = [
            (ViewMode::Realtime, Workspace::Model, [0x1b, 0x1d, 0x21]),
            (ViewMode::Realtime, Workspace::Model, [0xee, 0xf0, 0xf3]),
            (ViewMode::Matcap, Workspace::Model, [0x1b, 0x1d, 0x21]),
            (ViewMode::Realtime, Workspace::Render, [0xb0, 0xb4, 0xba]),
        ];
        let mut sheet = image::RgbImage::new(SIDE * 4, SIDE * 2);
        for row in 0..2 {
            if row == 0 {
                b.act(|v, cx| match arrow {
                    Some((at, dir)) => assert!(v.blend_handle_move(away(at, dir * 40.0), false, cx)),
                    None => v.set_value(6.0, cx),
                });
                assert!(b.act(|v, _| v.scene.covered()), "{name}: drawn here");
            } else {
                b.drop_at(arrow.map_or(away(at, Vec2::new(8.0, 0.0)), |(at, dir)| away(at, dir * 40.0)));
                b.built();
                b.act(|v, cx| {
                    if arrow.is_some() {
                        return;
                    }
                    let set = move |d: &mut serde_json::Map<String, Value>| {
                        let f = d["features"].as_array_mut().unwrap().iter_mut().find(|f| f["id"] == "f1").unwrap();
                        f[kind.field()] = json!(6.0);
                        Ok(())
                    };
                    v.edit(set, cx).unwrap();
                });
                b.built();
                assert!(!b.act(|v, _| v.scene.covered()), "{name}: the engine's");
            }
            for (i, (mode, space, back)) in looks.iter().enumerate() {
                b.act(|v, _| {
                    v.win.display.view_mode = *mode;
                    v.win.display.workspace = *space;
                    v.win.background = *back;
                });
                let one = still(&mut b, &mut r, SIDE);
                image::imageops::replace(&mut sheet, &one, i64::from(SIDE) * i as i64, i64::from(SIDE) * row);
            }
            b.act(|v, _| v.win.display.view_mode = ViewMode::Realtime);
        }
        sheet.save(into.join(format!("{name}.png"))).unwrap();
        b.cx.simulate_keystrokes("escape");
    }
}

/// How far the surface on screen lies from each of `at`, 0 where the edge through it is sharp.
fn gaps(b: &mut Bench, at: &[Vec3]) -> Vec<f32> {
    b.act(|v, _| {
        let near = |p: Vec3| {
            let all = v.scene.bodies.iter().flat_map(|body| {
                body.indices.chunks_exact(3).map(move |t| {
                    let [x, y, z] = [0, 1, 2].map(|k| body.vertices[t[k] as usize].position());
                    closest_on_triangle(p, x, y, z).distance(p)
                })
            });
            all.fold(f32::INFINITY, f32::min)
        };
        at.iter().map(|p| near(*p)).collect()
    })
}

/// Checks the frames of the next few ms, builds included: feature `id` has its size on the edges through `on`, and
/// those through `off` are sharp.
fn on_these_alone(b: &mut Bench, id: &str, on: &[Vec3], off: &[Vec3], when: &str) {
    for _ in 0..12 {
        let f = b.feature(id);
        let of_size = |k: &str, per: f64| f[k].as_f64().map(|v| v * per);
        // On a square edge.
        let want = of_size("radius", 2f64.sqrt() - 1.0).or(of_size("distance", 0.5f64.sqrt())).unwrap() as f32;
        assert!(want > 0.0, "{when}: {f}");
        for got in gaps(b, on) {
            assert!((got - want).abs() < 0.01 * want + 0.01, "{when}: {got} for {want}");
        }
        for got in gaps(b, off) {
            assert!(got < 1e-3, "{when}: {got} off an edge that was not picked");
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        b.act(|v, cx| v.drain(cx));
    }
}

/// Presses the edge at `at`, drags it to a round and gives its feature, its middle and the way that makes it grow.
fn pull_edge(b: &mut Bench, (at, along): (Point<Pixels>, Vec2)) -> (String, Vec3, Vec2) {
    b.act(|v, _| v.scene.bodies[0].warm_sharpness());
    b.down(at);
    // Far enough to start, too little for a size.
    b.to(away(at, along.perp() * 4.05));
    assert!(b.act(|v, _| v.blend.as_ref().is_some_and(|x| x.signed() == 0.0)));
    b.to(away(at, along.perp() * 20.0));
    let way = if b.act(|v, _| v.blend.as_ref().unwrap().signed()) > 0.0 { along.perp() } else { -along.perp() };
    b.to(away(at, way * 30.0));
    let f = b.doc()["features"].as_array().unwrap().last().unwrap().clone();
    let point = Vec3::from_array(std::array::from_fn(|i| f["edges"][0]["point"][i].as_f64().unwrap() as f32));
    (f["id"].as_str().unwrap().to_string(), point, way)
}

#[gpui::test]
fn an_edge_dragged_after_esc_has_the_round_and_the_one_before_is_sharp(app: &mut TestAppContext) {
    for built in [false, true] {
        let Some(mut b) = bench(app, turned_box()) else { return };
        let (one, two) = (b.edge_spot(), b.low_edge_spot());
        let (first, a, way) = pull_edge(&mut b, one);
        if built {
            b.built();
            b.to(away(one.0, way * 34.0));
        }
        b.cx.simulate_keystrokes("escape");
        b.drop_at(one.0);
        assert!(b.act(|v, _| v.engine_behind()));
        let (id, p, way) = pull_edge(&mut b, two);
        assert_eq!(id, first);
        assert!(a.distance(p) > 1.0);
        on_these_alone(&mut b, &id, &[p], &[a], "before the answer");
        b.built();
        for px in [40.0, 50.0, 25.0] {
            b.to(away(two.0, way * px));
            on_these_alone(&mut b, &id, &[p], &[a], "after it");
        }
        b.cx.simulate_keystrokes("escape");
        b.drop_at(two.0);
        b.built();
        assert_eq!(gaps(&mut b, &[a, p]).iter().filter(|g| **g > 1e-3).count(), 0);
    }
}

/// The box and a second one beside it.
fn two_boxes() -> Value {
    let mut f = turned_box();
    let more = json!([
        {"id": "box2", "type": "box", "length": 20, "width": 16, "height": 12},
        {"id": "mv2", "type": "move", "dx": 50, "dy": 8, "dz": 5, "rx": 10, "ry": 25, "rz": 40, "bodies": ["body2"]}
    ]);
    f.as_array_mut().unwrap().extend(more.as_array().unwrap().clone());
    f
}

#[gpui::test]
fn the_tools_arrow_rounds_the_edges_it_has_now(app: &mut TestAppContext) {
    for kind in [Treatment::Fillet, Treatment::Chamfer] {
        for built in [false, true] {
            // Edges 0 and 1 meet, 2 is far from both and 3 is on the other body.
            for (before, after) in
                [(&[0][..], &[0, 2][..]), (&[0], &[0, 1]), (&[0, 2], &[2]), (&[0], &[3]), (&[1], &[2, 3])]
            {
                let when = format!("{kind:?} {before:?} to {after:?}, built {built}");
                let Some(mut b) = bench(app, two_boxes()) else { return };
                let corner = at_one_corner(&mut b);
                let (picks, mids) = b.act(|v, _| {
                    assert_eq!(v.scene.bodies.len(), 2);
                    let lines = &v.scene.bodies[0].lines;
                    let apart = |l: &Vec<Vec3>| corner[..2].iter().all(|c| l.iter().all(|p| !lines[*c].contains(p)));
                    let far = lines.iter().position(apart).unwrap();
                    let all = [(0, corner[0]), (0, corner[1]), (0, far), (1, 4)];
                    all.map(|(body, line)| {
                        let body = &v.scene.bodies[body];
                        let mid = (body.lines[line][0] + *body.lines[line].last().unwrap()) * 0.5;
                        let pick =
                            json!({"kind": "edge", "by": "nearest", "point": mid.to_array(), "body": body.source.id});
                        (pick, mid)
                    })
                    .into_iter()
                    .unzip::<_, _, Vec<Value>, Vec<Vec3>>()
                });
                let of = |list: &[usize]| list.iter().map(|&i| picks[i].clone()).collect::<Vec<_>>();
                let (at, dir) = arrow(&mut b, &of(before), kind);
                b.down(at);
                b.act(|v, cx| v.blend_handle_move(away(at, dir * 10.0), false, cx));
                if built {
                    b.built();
                }
                b.act(|v, cx| v.blend_handle_move(away(at, dir * 14.0), false, cx));
                b.drop_at(away(at, dir * 14.0));
                let edges = of(after);
                b.act(|v, cx| {
                    let set = move |d: &mut crate::tools::Doc| {
                        let list = d["features"].as_array_mut().unwrap();
                        list.iter_mut().find(|f| f["id"] == "f1").unwrap()["edges"] = json!(edges);
                        Ok(())
                    };
                    v.edit(set, cx).unwrap();
                });
                let (at, dir) = held_at(&mut b);
                b.down(at);
                let on: Vec<Vec3> = after.iter().map(|&i| mids[i]).collect();
                let off: Vec<Vec3> = (0..4).filter(|i| !after.contains(i)).map(|i| mids[i]).collect();
                for px in [4.0, 8.0, 2.0] {
                    b.act(|v, cx| v.blend_handle_move(away(at, dir * px), false, cx));
                    assert!(b.act(|v, _| v.round_drawn()), "{when} at {px}");
                    on_these_alone(&mut b, "f1", &on, &off, &when);
                }
                b.built();
                on_these_alone(&mut b, "f1", &on, &off, &when);
                assert_eq!(b.errors(), Vec::<String>::new());
                b.drop_at(at);
                b.built();
            }
        }
    }
}

#[gpui::test]
fn a_size_that_builds_past_a_refused_one_lifts_the_limit(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, with_round()) else { return };
    let s = b.find(round_of(3.0, false));
    b.down(s.at);
    b.to(away(s.at, Vec2::new(5.0, 0.0)));
    b.act(|v, cx| v.set_value(4.0, cx));
    b.built();
    b.act(|v, _| v.round_now.as_mut().unwrap().refuse(5.0));
    for (size, on_screen) in [(4.5, 4.5), (6.0, 4.0)] {
        b.act(|v, cx| v.set_value(size, cx));
        let got = shown(&mut b).1.unwrap();
        assert!((got - on_screen).abs() < 0.05, "{got} for {size}");
    }
    b.built();
    b.act(|v, cx| v.set_value(6.5, cx));
    let got = shown(&mut b).1.unwrap();
    assert!((got - 6.5).abs() < 0.05, "{got} once 6 was built");
    b.drop_at(s.at);
    b.built();
}

/// The box with round `old` of 3 and round `other` of 2 on an edge away from it.
fn two_rounds() -> Value {
    let edge = |x: i32, y: i32| json!([{"kind": "edge", "by": "nearest", "point": [x, y, 0], "body": "body1"}]);
    let mut f = turned_box();
    let list = f.as_array_mut().unwrap();
    list.insert(1, json!({"id": "old", "type": "fillet", "radius": 3, "edges": edge(15, -12)}));
    list.insert(2, json!({"id": "other", "type": "fillet", "radius": 2, "edges": edge(-15, -12)}));
    f
}

/// The radius on screen of each round, by the feature that owns it.
fn radii(b: &mut Bench) -> std::collections::BTreeMap<String, f32> {
    b.act(|v, _| {
        let body = &v.scene.bodies[0];
        let mut all = std::collections::BTreeMap::new();
        for at in &body.vertices {
            let Some(owner) = body.owner(at.face).filter(|o| !all.contains_key(*o)) else { continue };
            if let Shape::Round { radius, .. } = drag::shape(body, at.face, at.normal(), at.position()) {
                all.insert(owner.to_string(), radius);
            }
        }
        all
    })
}

/// Binds `old` to a parameter of `r`.
fn param(b: &mut Bench, r: f64) {
    b.act(|v, cx| {
        let set = move |d: &mut crate::tools::Doc| {
            d["parameters"]["r"] = json!(r);
            d["features"][1]["radius"] = json!("r");
            Ok(())
        };
        v.edit(set, cx).unwrap();
    });
}

/// How the part got its round `old` back to 3 with the engine still at 5.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Back {
    Esc,
    Undo,
    Param,
}

/// The part with `old` drawn at 5 and back at 3 in the document alone.
fn behind(app: &mut TestAppContext, how: Back) -> Option<Bench<'_>> {
    let mut b = bench(app, two_rounds())?;
    match how {
        Back::Esc => {
            let s = b.find(round_of(3.0, false));
            b.down(s.at);
            b.to(away(s.at, Vec2::new(5.0, 0.0)));
            b.act(|v, cx| v.set_value(5.0, cx));
            b.built();
            assert!((radii(&mut b)["old"] - 5.0).abs() < 0.05);
            b.cx.simulate_keystrokes("escape");
            b.drop_at(s.at);
        }
        Back::Undo => {
            let s = b.find(round_of(3.0, false));
            b.down(s.at);
            b.to(away(s.at, Vec2::new(5.0, 0.0)));
            b.act(|v, cx| v.set_value(5.0, cx));
            b.drop_at(s.at);
            b.built();
            b.act(|v, cx| v.undo(cx));
        }
        Back::Param => {
            param(&mut b, 5.0);
            b.built();
            assert!((radii(&mut b)["old"] - 5.0).abs() < 0.05);
            param(&mut b, 3.0);
        }
    }
    assert_eq!(b.errors(), Vec::<String>::new());
    assert!(b.act(|v, _| v.engine_behind()), "{how:?}");
    Some(b)
}

/// An edge that ends away from both rounds.
fn far_edge(b: &mut Bench) -> (Point<Pixels>, Vec2) {
    let rounds: Vec<Vec3> = b.act(|v, _| {
        let body = &v.scene.bodies[0];
        let round = |f| matches!(body.owner(f), Some("old" | "other"));
        body.vertices
            .iter()
            .filter(|p| {
                round(p.face) && !matches!(drag::shape(body, p.face, p.normal(), p.position()), Shape::Flat { .. })
            })
            .map(|p| p.position())
            .collect()
    });
    let far = move |p: Vec3| rounds.iter().all(|q| q.distance(p) > 1.0);
    b.edge_where(move |p, q| far(p) && far(q))
}

/// Checks that from the first answer on every frame has `old` at 3 and `id` at its own size.
fn stays_back(b: &mut Bench, id: &str, when: &str) {
    let got = radii(b);
    let f = b.feature(id);
    let want = f["radius"].as_f64().unwrap() as f32;
    assert!((got["old"] - 3.0).abs() < 0.05, "{when}: {got:?}");
    assert!((got[id] - want).abs() < 0.01 * want + 0.01, "{when}: {got:?} for {want}");
}

#[gpui::test]
fn an_undone_size_of_another_round_stays_away_while_an_edge_is_dragged(app: &mut TestAppContext) {
    for how in [Back::Esc, Back::Undo, Back::Param] {
        let Some(mut b) = behind(app, how) else { return };
        let spot = far_edge(&mut b);
        let (id, _, way) = pull_edge(&mut b, spot);
        assert!(b.act(|v, _| v.round_drawn()), "{how:?}");
        for px in [40.0, 50.0, 25.0] {
            b.built();
            stays_back(&mut b, &id, &format!("{how:?}, built"));
            b.to(away(spot.0, way * px));
            assert!(b.act(|v, _| v.round_drawn()), "{how:?} at {px}");
            stays_back(&mut b, &id, &format!("{how:?} at {px}"));
        }
        b.drop_at(away(spot.0, way * 25.0));
        b.built();
        stays_back(&mut b, &id, &format!("{how:?}, let go"));
    }
}

#[gpui::test]
fn an_undone_size_of_another_round_stays_away_while_a_round_is_dragged(app: &mut TestAppContext) {
    for how in [Back::Esc, Back::Undo, Back::Param] {
        for refused in [false, true] {
            let Some(mut b) = behind(app, how) else { return };
            let s = b.find(round_of(2.0, false));
            b.down(s.at);
            b.to(away(s.at, Vec2::new(5.0, 0.0)));
            assert_eq!(b.act(|v, _| v.push.as_ref().map(|p| p.grip.feature.clone())).as_deref(), Some("other"));
            if refused {
                b.act(|v, cx| v.set_value(300.0, cx));
                b.built();
                assert!(!b.errors().is_empty(), "{how:?}");
                let got = radii(&mut b);
                let near = |id: &str, r: f32| (got[id] - r).abs() < 0.05;
                assert!(near("old", 3.0) && near("other", 2.0), "{how:?}, refused: {got:?}");
            }
            for size in [2.5, 4.0, 1.5] {
                b.act(|v, cx| v.set_value(size, cx));
                if size != 2.5 {
                    assert!(b.act(|v, _| v.round_drawn()), "{how:?} at {size}");
                    stays_back(&mut b, "other", &format!("{how:?} at {size}, refused {refused}"));
                }
                b.built();
                stays_back(&mut b, "other", &format!("{how:?} at {size}, built, refused {refused}"));
            }
            b.drop_at(s.at);
            b.built();
        }
    }
}

#[gpui::test]
fn an_undone_size_of_another_round_stays_away_while_the_arrow_is_dragged(app: &mut TestAppContext) {
    for kind in [Treatment::Fillet, Treatment::Chamfer] {
        let Some(mut b) = bench(app, two_rounds()) else { return };
        param(&mut b, 5.0);
        b.built();
        let mid = far_edge(&mut b).0;
        let line = b.act(|v, _| {
            let at = |l: &Vec<Vec3>| v.to_screen((l[0] + *l.last().unwrap()) * 0.5).unwrap() + v.win.bounds.origin;
            v.scene.bodies[0].lines.iter().position(|l| l.len() == 2 && at(l) == mid).unwrap()
        });
        let picks = picks(&mut b, &[line]);
        let (at, dir) = arrow(&mut b, &picks, kind);
        param(&mut b, 3.0);
        b.down(at);
        for px in [8.0, 14.0, 5.0] {
            b.act(|v, cx| v.blend_handle_move(away(at, dir * px), false, cx));
            assert!(b.act(|v, _| v.round_drawn()), "{kind:?} at {px}");
            if px != 8.0 {
                assert!((radii(&mut b)["old"] - 3.0).abs() < 0.05, "{kind:?} at {px}: {:?}", radii(&mut b));
            }
            b.built();
            assert!((radii(&mut b)["old"] - 3.0).abs() < 0.05, "{kind:?} at {px}, built: {:?}", radii(&mut b));
        }
        b.drop_at(at);
        b.built();
        assert_eq!(b.errors(), Vec::<String>::new());
    }
}

#[gpui::test]
fn a_round_whose_radius_is_a_parameter_stays_past_its_limit(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, two_rounds()) else { return };
    param(&mut b, 3.0);
    b.built();
    let s = b.find(round_of(3.0, false));
    b.down(s.at);
    b.to(away(s.at, Vec2::new(5.0, 0.0)));
    for (size, shows) in [(4.0, 4.0), (6.0, 6.0), (80.0, 6.0), (90.0, 6.0), (5.0, 5.0), (85.0, 5.0)] {
        b.act(|v, cx| v.set_value(size, cx));
        assert_eq!(b.doc()["parameters"]["r"].as_f64(), Some(size));
        b.built();
        let all = radii(&mut b);
        assert!(all.get("old").is_some_and(|r| (r - shows).abs() < 0.05), "{size}: {all:?}");
        assert!(all.get("other").is_some_and(|r| (r - 2.0).abs() < 0.05), "{size}: {all:?}");
        assert_eq!(b.errors().is_empty(), size < 80.0, "{size}");
    }
    b.drop_at(s.at);
    b.built();
}
