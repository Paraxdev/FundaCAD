use gpui::{point, px, Pixels, Point};
use serde_json::json;

use super::*;

/// What the shell's window tests aim at and read, see shell/freeform_panel_tests.rs.
impl Viewport {
    /// Turns the view until the part `name` can be pressed clear of the panels and the gizmo, and gives a spot on it.
    pub(crate) fn freeform_aim(&mut self, name: &str) -> Point<Pixels> {
        let want = self.freeform_named(name);
        let (lo, hi) = self
            .freeform
            .as_ref()
            .unwrap()
            .sculpt
            .cage()
            .points
            .iter()
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(DVec3::from(*p)), hi.max(DVec3::from(*p)))
            });
        let middle = self.freeform_world(((lo + hi) / 2.0).to_array());
        self.win.camera.fit(middle, (hi - lo).length() as f32 * 0.7);
        for i in 0..160 {
            if i > 0 {
                (self.win.camera.yaw, self.win.camera.pitch) =
                    ((i % 32) as f32 * 0.2, [0.45, -0.35, 0.9, -0.9, 0.1][i / 32]);
            }
            let s = &self.freeform.as_ref().unwrap().sculpt;
            let line = match want {
                Part::Point(p) => vec![s.handles()[p as usize]],
                Part::Edge(e) => s.line(s.edge_at(e).unwrap()),
                Part::Face(f) => {
                    let outline = s.outline(f);
                    let sum = outline.iter().fold(DVec3::ZERO, |sum, p| sum + DVec3::from(*p));
                    vec![(sum / outline.len() as f64).to_array()]
                }
            };
            for p in &line {
                let Some(on) = self.to_screen(self.freeform_world(*p)) else { continue };
                if !(620.0..1100.0).contains(&on.x.as_f32()) || !(220.0..900.0).contains(&on.y.as_f32()) {
                    continue;
                }
                let found = self.freeform_part_at(on, 1.0).map(|(p, _)| p);
                if found == Some(want) && self.freeform_handle_at(on).is_none() {
                    return on;
                }
            }
        }
        let c = &self.win.camera;
        panic!("{name} is never in sight, {:?} {} {:?}", c.target, c.distance, self.win.bounds);
    }

    fn freeform_named(&self, name: &str) -> Part {
        let s = &self.freeform.as_ref().unwrap().sculpt;
        let n: usize = name[1..].parse().unwrap();
        match &name[..1] {
            "p" => Part::Point(n as u32),
            "e" => Part::Edge(s.edges[n]),
            _ => Part::Face(n as u32),
        }
    }

    /// Whether the whole body is in view once the camera has come to rest.
    pub(crate) fn freeform_all_shown(&mut self) -> bool {
        if let Some(to) = self.win.motion.heading().cloned() {
            self.win.camera = to;
        }
        let cage = self.freeform.as_ref().unwrap().sculpt.cage();
        let mut on = cage.points.iter().map(|p| self.to_screen(self.freeform_world(*p)));
        on.all(|at| at.is_some_and(|at| self.win.bounds.contains(&at)))
    }

    /// Where the point or part stands on the screen now.
    pub(crate) fn freeform_shown_at(&self, n: usize) -> Point<Pixels> {
        let p = self.freeform.as_ref().unwrap().sculpt.handles()[n];
        self.to_screen(self.freeform_world(p)).unwrap()
    }

    pub(crate) fn freeform_arrow(&self, axis: usize) -> Point<Pixels> {
        let b = self.win.bounds;
        let (w, h) = (b.size.width.as_f32() as usize, b.size.height.as_f32() as usize);
        let spots = (0..w).step_by(3).flat_map(|x| (0..h).step_by(3).map(move |y| (x, y)));
        let mut on = spots.map(|(x, y)| b.origin + point(px(x as f32), px(y as f32)));
        on.find(|p| self.freeform_handle_at(*p) == Some(Handle::Arrow(axis))).expect("the arrow is drawn")
    }

    pub(crate) fn freeform_camera(&self) -> (f32, f32) {
        (self.win.camera.yaw, self.win.camera.pitch)
    }
}

fn owned_by(id: &str, step: &str) -> Arc<Body> {
    Arc::new(Body { id: id.into(), face_owners: vec![Some(step.into())], ..Body::default() })
}

#[test]
fn the_shape_drawn_here_takes_the_place_of_what_its_step_built() {
    let shared = Body { face_owners: vec![Some("ff3".into()), Some("f9".into())], ..Body::default() };
    let shared = Arc::new(Body { id: "e".into(), ..shared });
    let mut bodies = vec![owned_by("a", "f1"), owned_by("b", "ff1"), owned_by("c", "f2"), owned_by("d", "ff1"), shared];
    stand_in(&mut bodies, "ff1", owned_by("live", "ff1"));
    let ids = |b: &[Arc<Body>]| b.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&bodies), ["a", "live", "c", "d", "e"], "a copy of it stays");
    stand_in(&mut bodies, "ff2", owned_by("new", "ff2"));
    assert_eq!(ids(&bodies), ["a", "live", "c", "d", "e", "new"]);
    stand_in(&mut bodies, "ff3", owned_by("none", "ff3"));
    assert_eq!(ids(&bodies), ["a", "live", "c", "d", "e", "new"], "a body it shares stays as built");
}

#[test]
fn only_what_the_editor_owns_is_written_to_the_step() {
    let mut f = json!({"id": "ff1", "type": "freeform", "origin": [1, 2, 3], "name": "Grip", "points": [], "faces": [],
        "creases": [[0, 1, 1.0]], "result": "surface", "symmetry": ["x"]});
    let mut stored: Freeform =
        serde_json::from_value(json!({"id": "ff1", "origin": [1, 2, 3], "points": [], "faces": []})).unwrap();
    stored.set_cage(&Start::new(Form::Block).cage(&[]).unwrap().0);
    store(&mut f, &stored);
    assert_eq!((f["name"].as_str(), &f["origin"]), (Some("Grip"), &json!([1, 2, 3])));
    assert_eq!(f["points"].as_array().unwrap().len(), 26);
    assert!(["creases", "result", "symmetry"].iter().all(|k| f.get(*k).is_none()), "{f}");
}

#[test]
fn a_box_takes_points_or_the_kind_that_is_asked_for() {
    let mut s = Sculpt::new(Start::new(Form::Sheet).cage(&[]).unwrap().0, &[]).unwrap();
    let flat = |line: Vec<P3>| Some(line.into_iter().map(|p| Vec2::new(p[0] as f32, p[1] as f32)).collect());
    let (half, _) = drag_box(Vec2::new(-1.0, -100.0), Vec2::new(100.0, 100.0));
    assert_eq!(boxed(&s, &half, Mode::Window, flat).len(), 15);
    s.filter = Filter::Faces;
    assert_eq!(boxed(&s, &half, Mode::Window, flat).len(), 8);
    assert!(boxed(&s, &half, Mode::Crossing, flat).len() >= 8);
    s.filter = Filter::Edges;
    let edges = boxed(&s, &half, Mode::Window, flat);
    assert!(edges.iter().all(|p| matches!(p, Part::Edge(_))) && edges.len() == 22, "{}", edges.len());
}
