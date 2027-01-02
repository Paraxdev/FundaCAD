//! The shot run's `select:` and `light:` steps, which pick by scene index with no pointer: `b<body>`, `f<body>.<face>`
//! and `e<body>.<edge>`, `k<sketch id>` for a finished sketch, comma separated, `s<shape id>` for a sketch shape while
//! sketching, `p<shape id>:<pole>` for a control point of a selected one, or `t<x>:<y>:<text>` to place text while
//! Text is armed, `@<x>:<y>` for a point given to a sketch tool. `o<step id>` opens a step as a double
//! click on it in History does.

use gpui::{App, Context, Entity, WeakEntity};

use super::{CanvasClick, CanvasTarget, Viewport};
use crate::freeform::drawn::From;
use crate::freeform::start::Form;
use crate::selection::Pick;

thread_local! {
    static VIEWPORT: std::cell::RefCell<Option<WeakEntity<Viewport>>> = const { std::cell::RefCell::new(None) };
}

pub fn hold(viewport: &Entity<Viewport>) {
    VIEWPORT.set(Some(viewport.downgrade()));
}

/// `light` lights the first pick as a hover does, else the picks become the selection.
pub fn run(spec: &str, light: bool, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    v.update(cx, |v, cx| v.shot_picks(spec, light, cx));
}

/// Stands the camera at the eye, looking at the target, with a field of view in degrees when a seventh number follows.
pub fn camera(spec: &str, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    let n: Vec<f32> = spec.split(',').filter_map(|v| v.trim().parse().ok()).collect();
    let [ex, ey, ez, tx, ty, tz, ref fov @ ..] = n[..] else {
        return log::error!("shot: camera:{spec} wants an eye and a target");
    };
    if let [fov] = *fov {
        super::camera::set_fov(fov);
    }
    let target = glam::Vec3::new(tx, ty, tz);
    let away = glam::Vec3::new(ex, ey, ez) - target;
    let distance = away.length().max(1e-3);
    let to = super::camera::Camera { target, yaw: away.y.atan2(away.x), pitch: (away.z / distance).asin(), distance };
    v.update(cx, |v, cx| v.fly_to(to, cx));
}

/// Writes the picture of the view to `<scale>,<path>`.
pub fn picture(spec: &str, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    let Some((scale, path)) = spec.split_once(',').and_then(|(s, p)| Some((s.parse().ok()?, p.into()))) else {
        return log::error!("shot: picture:{spec} wants a scale and a path");
    };
    crate::shell::render_dock::picture_for_shot(&v, path, scale, cx);
}

/// The menu a right click opens, at `<x>,<y>` for a body by its scene index, `b<body>`, or for empty space, `empty`.
pub fn menu(spec: &str, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    let mut parts = spec.split(',').map(str::trim);
    let on = parts.next().and_then(|p| p.strip_prefix('b')).and_then(|n| n.parse::<usize>().ok());
    let mut side = || parts.next().and_then(|n| n.parse().ok()).map(gpui::px).unwrap_or_default();
    let at = gpui::point(side(), side());
    v.update(cx, |v, cx| {
        let body = on.and_then(|i| v.bodies().get(i)).map(|b| b.id.clone());
        let target = body.map_or(CanvasTarget::Empty, CanvasTarget::Body);
        cx.emit(CanvasClick { at, target });
    });
}

/// Opens the source picker of `<material>:<input>` at `<x>,<y>`, the material picker of its Library material node
/// or the text of its Script node.
pub fn source(spec: &str, window: &mut gpui::Window, cx: &mut App) {
    use super::shader_graph::LIBRARY;
    use super::shader_program::script::SCRIPT;
    use crate::shell::render_dock::{material_parts, script_node, shader_editor, source_picker};
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    let mut parts = spec.split([':', ',']).map(str::trim);
    let (Some(material), Some(input)) = (parts.next(), parts.next()) else { return };
    let mut side = || parts.next().and_then(|n| n.parse().ok()).map(gpui::px).unwrap_or_default();
    let at = gpui::point(side(), side());
    if input == LIBRARY {
        let node = shader_editor::graph_of(&v, material, cx)
            .and_then(|(g, _)| g.nodes.into_iter().find(|n| n.kind == LIBRARY));
        return node.into_iter().for_each(|n| material_parts::choose(&v, material, &n.id, at, window, cx));
    }
    if input == SCRIPT {
        let node =
            shader_editor::graph_of(&v, material, cx).and_then(|(g, _)| g.nodes.into_iter().find(|n| n.kind == SCRIPT));
        return node.into_iter().for_each(|n| script_node::open(&v, material, &n.id, window, cx));
    }
    let to = shader_editor::graph_of(&v, material, cx).and_then(|(g, _)| g.principled().map(|n| n.id.clone()));
    let Some(to) = to else { return };
    let what = source_picker::For::Input { to, input: input.into(), panel: true };
    source_picker::open(&v, material, what, source_picker::beside(at), window, cx);
}

/// Gives the viewport the keyboard focus a click in it would, so key steps reach the sketch tools.
pub fn focus(window: &mut gpui::Window, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(|v| v.as_ref().and_then(WeakEntity::upgrade)) else { return };
    let focus = v.update(cx, |v, cx| v.sketch_focus(cx));
    window.focus(&focus, cx);
}

impl Viewport {
    fn shot_picks(&mut self, spec: &str, light: bool, cx: &mut Context<Self>) {
        if let Some(id) = spec.strip_prefix('o') {
            let _ = self.open_joint_step(id, cx)
                || self.open_mechanism_step(id, cx)
                || self.open_freeform_step(id, cx)
                || self.open_sketch_step(id, cx)
                || self.open_tool_step(id, cx);
            return;
        }
        // On a freeform body `select:` picks points as `p<n>`, edges as `e<n>` in the drawn order and faces as `f<n>`.
        if self.freeform_step().is_some() {
            for token in spec.split(',').map(str::trim) {
                // `from:<shape>.<sketch>.<piece>.<axis>` starts over.
                if let Some(spec) = token.strip_prefix("from:") {
                    let mut parts = spec.split('.');
                    self.freeform_start_form(Form::from_id(parts.next().unwrap_or_default()), cx);
                    let mut n = || parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                    self.freeform_start_from(From { sketch: n(), piece: n(), axis: n() }, cx);
                    continue;
                }
                self.freeform_pick_named(token, cx);
            }
            return;
        }
        // While a mechanism is made, `select:` clicks edges as `e<body>.<edge>` and takes choices as `c<number>`.
        if self.mechanism_picking() {
            for token in spec.split(',').map(str::trim) {
                if let Some(n) = token.strip_prefix('c').and_then(|n| n.parse::<usize>().ok()) {
                    self.mechanism_choose(n.saturating_sub(1), cx);
                } else if let Some((b, e)) = token.strip_prefix('e').and_then(|r| r.split_once('.')) {
                    let pick = b.parse().ok().zip(e.parse().ok()).and_then(|(b, e)| self.edge_pick(b, e));
                    if let Some(pick) = pick {
                        self.mechanism_take(&pick, cx);
                    }
                }
            }
            return;
        }
        // While Text is armed, `select:t<x>:<y>:<text>` clicks at sketch point x, y, fills the form and adds the text,
        // `light:` leaves the form open on it.
        if let Some(rest) = spec.strip_prefix('t').filter(|_| self.texting()) {
            let mut it = rest.splitn(3, ':');
            let n = |v: Option<&str>| v.and_then(|v| v.trim().parse::<f64>().ok());
            let (Some(x), Some(y), Some(s)) = (n(it.next()), n(it.next()), it.next()) else { return };
            let p = glam::DVec2::new(x, y);
            let Some(plane) = self.sketch.as_ref().map(|e| e.plane) else { return };
            let screen = self.to_screen(plane.to_3d(p).as_vec3()).unwrap_or_default();
            self.text_place(p, None, screen, 0., cx);
            self.text_fill(s, cx);
            if !light {
                self.text_commit(cx);
            }
            return;
        }
        // While Project is armed, `select:` with `e<body>.<edge>` or `f<body>.<face>` is a Project click on that edge
        // or face, and `light:` lights it as a hover does.
        if self.projecting() && !light {
            for token in spec.split(',').map(str::trim) {
                let (kind, rest) = token.split_at(token.len().min(1));
                let mut n = rest.split('.').map(|v| v.parse::<usize>().ok());
                let Some(bi) = n.next().flatten().filter(|b| *b < self.scene.bodies.len()) else { continue };
                let i = n.next().flatten().unwrap_or(0);
                let scene = &self.scene.bodies[bi];
                let body = scene.source.id.clone();
                let point = match kind {
                    "f" => super::popup_spot::face_centre(scene, i as u32).map(|(at, _)| at),
                    "e" => self.picking.lines().get(bi).and_then(|l| l.get(i)).and_then(|l| super::edges::midpoint(l)),
                    _ => None,
                };
                let Some(point) = point.map(|p| p.to_array()) else { continue };
                use crate::sketch::project::Target;
                let target = if kind == "f" { Target::Face { body, point } } else { Target::Edge { body, point } };
                self.project_request(target, cx);
            }
            return;
        }
        // While sketching, `select:@<x>:<y>` gives the armed tool a click at sketch point x, y, `light:` a cursor there.
        if let Some((x, y)) = spec.strip_prefix('@').and_then(|r| r.split_once(':')) {
            let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) else { return };
            let (p, ppm) = (glam::DVec2::new(x, y), self.px_per_mm());
            self.sketch_do(cx, |e| match light {
                true => {
                    e.hover(p, ppm);
                    None
                }
                false => e.click_with(p, ppm, false),
            });
            return;
        }
        let lit_model = light && self.projecting();
        if let Some(e) = self.sketch.as_mut().filter(|_| !lit_model) {
            // `s<shape id>` picks a sketch shape while sketching, `p<shape id>:<pole>` one of its control points.
            e.select_only(spec.split(',').filter_map(|t| t.trim().strip_prefix('s')).map(String::from).collect());
            e.pole = spec.split(',').find_map(|t| {
                let (id, k) = t.trim().strip_prefix('p')?.split_once(':')?;
                Some((id.to_string(), k.parse().ok()?))
            });
            return cx.notify();
        }
        let mut picks = Vec::new();
        for token in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let (kind, rest) = token.split_at(1);
            if kind == "k" {
                picks.push(Pick::Sketch { feature: rest.to_string() });
                continue;
            }
            let mut n = rest.split('.').map(|v| v.parse::<usize>().ok());
            let Some(bi) = n.next().flatten().filter(|b| *b < self.scene.bodies.len()) else { continue };
            let scene = &self.scene.bodies[bi];
            let body = scene.source.id.clone();
            let i = n.next().flatten().unwrap_or(0) as u32;
            // A pick carries where it landed, a `nearest` selector keeps it, so it is a point on the face or edge
            // as a click would give and not the origin, which the engine resolves to whatever face is nearest it.
            picks.push(match kind {
                "b" => Pick::Body { body },
                "f" => {
                    let Some((at, n)) = super::popup_spot::face_centre(scene, i) else { continue };
                    Pick::Face { body, face: i, point: at.to_array(), normal: n.to_array() }
                }
                "e" => {
                    let Some(line) = self.picking.lines().get(bi).and_then(|l| l.get(i as usize)) else { continue };
                    let Some(mid) = super::edges::midpoint(line) else { continue };
                    let dir = super::edges::straight(line).map(|d| d.to_array());
                    Pick::Edge { body, edge: i, mid: mid.to_array(), dir }
                }
                _ => continue,
            });
        }
        if light {
            self.light(picks.into_iter().next(), cx);
        } else {
            self.set_selection(picks, cx);
        }
    }
}
