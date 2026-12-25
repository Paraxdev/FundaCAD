use std::time::Instant;

use glam::{Vec2, Vec3};
use gpui::{point, px, Pixels, Point, TestAppContext};
use serde_json::{json, Value};

use super::{bench, facing, Bench};

/// Off the origin and turned, so no axis of it lines up with the world.
fn turned_box() -> Value {
    json!([
        {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
    ])
}

fn away(at: Point<Pixels>, by: Vec2) -> Point<Pixels> {
    at + point(px(by.x), px(by.y))
}

impl Bench<'_> {
    /// The middle of the visible straight edge nearest the middle of the view, and its direction on screen.
    fn edge_spot(&mut self) -> (Point<Pixels>, Vec2) {
        self.act(|v, _| {
            v.scene.bodies[0].warm_sharpness();
            let centre = v.win.bounds.center();
            let project = v.screen();
            let mut all: Vec<(f32, Point<Pixels>, Vec2)> = Vec::new();
            for l in v.picking.lines()[0].iter() {
                let mid = (l[0] + l[l.len() - 1]) * 0.5;
                let (Some(a), Some(b), Some(at)) = (project(l[0]), project(l[l.len() - 1]), v.to_screen(mid)) else {
                    continue;
                };
                if v.sees(mid) {
                    let d = at - centre;
                    all.push((d.x.as_f32().hypot(d.y.as_f32()), at, (b - a).normalize()));
                }
            }
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            (all[0].1, all[0].2)
        })
    }
}

#[gpui::test]
#[ignore = "prints the time one pointer event of a drag takes, with its frame"]
fn the_cost_of_a_pointer_event(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| facing(Vec3::Z)(s) || s.normal.z > 0.8);
    let (edge, along) = b.edge_spot();
    for (name, at, way) in [("face", top.at, Vec2::new(0.0, -1.0)), ("edge", edge, along.perp())] {
        b.down(at);
        let mut took: Vec<f64> = (1..=300)
            .map(|i| {
                let t = Instant::now();
                b.to(away(at, way * (6.0 + i as f32 * 0.4)));
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        assert!(b.act(|v, _| v.edits_held()), "{name} is held");
        b.cx.simulate_keystrokes("escape");
        b.drop_at(at);
        b.built();
        took.sort_by(f64::total_cmp);
        println!("{name}: median {:.3} ms, p90 {:.3} ms", took[150], took[270]);
    }
}

#[gpui::test]
fn a_bare_edge_drag_starts_past_four_px_and_at_zero(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let (edge, along) = b.edge_spot();
    for side in [1.0, -1.0] {
        let way = along.perp() * side;
        b.act(|v, _| v.scene.bodies[0].warm_sharpness());
        b.down(edge);
        let mut held = Vec::new();
        for px_off in [1.0, 2.5, 3.9, 4.2, 5.0] {
            b.to(away(edge, way * px_off));
            held.push(b.act(|v, _| v.blend.as_ref().map(|b| b.signed())));
        }
        assert_eq!(held, [None, None, None, Some(0.0), Some(0.0)]);
        b.drop_at(edge);
        assert!(b.act(|v, _| v.blend.is_none() && !v.blend_open()), "let go at 0 it leaves nothing");
        b.built();
        assert_eq!(b.doc()["features"].as_array().unwrap().len(), 2);
    }
}
