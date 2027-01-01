//! FundaCAD 1's view cube (viewCube.ts): a labelled cube at the stage's top right, left of the view controls, turned
//! with the camera. A face turns to that standard view, an edge or corner nub to look along it. Right click on a face
//! redefines that side from a model face, or resets it.

#[cfg(test)]
#[path = "view_cube_tests.rs"]
mod tests;

use glam::{Mat3, Vec2, Vec3};
use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::commands;
use crate::i18n::{t, t_with};
use crate::overlay::{self, MenuItem, MenuRow};
use crate::theme::{Rgb, Theme, UI_FONT, W_SEMIBOLD};
use crate::ui::compact;
use crate::viewport::Viewport;

/// The corner box at Medium viewport labels, px.
pub const SIZE: f32 = 120.;
/// The most of a phone's width and height a large one takes, so a notice still fits beside it.
const PHONE_SHARE: (f32, f32) = (0.32, 0.36);
/// The gap to the stage's top and to the view controls.
pub const MARGIN: f32 = 14.;
const HALF: f32 = 0.5;
/// Framed a little past the cube's half diagonal.
const FRAME: f32 = 1.15;
const PLATE: f32 = 0.78;
const BODY: f32 = 0.97;
const EDGE_NUB: f32 = 0.16;
const CORNER_NUB: f32 = 0.18;
const NUB_IDLE_OPACITY: f32 = 0.35;
const NUB_HOVER_OPACITY: f32 = 0.95;
/// A plate seen straight on, px of the box.
const PLATE_W: f32 = PLATE * SIZE / (2. * FRAME);
const LABEL_W: f32 = 60.;
const LABEL_H: f32 = 16.;
/// FC1 paintLabel's dot under the label of a redefined side.
const MARK: f32 = 4.;
const MARK_DROP: f32 = 3.;

/// The corner box as the viewport label size has it, px.
pub fn size() -> f32 {
    let size = (SIZE * crate::prefs::label_size::scale()).round();
    match compact::now() {
        now if now.on => size.min((now.w * PHONE_SHARE.0).min(now.h * PHONE_SHARE.1).max(SIZE)),
        _ => size,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 6] = [Side::Front, Side::Back, Side::Right, Side::Left, Side::Top, Side::Bottom];

    pub fn normal(self) -> Vec3 {
        match self {
            Side::Front => Vec3::NEG_Y,
            Side::Back => Vec3::Y,
            Side::Right => Vec3::X,
            Side::Left => Vec3::NEG_X,
            Side::Top => Vec3::Z,
            Side::Bottom => Vec3::NEG_Z,
        }
    }

    pub fn label(self) -> String {
        t_with("viewport.cube.face", &[("side", self.command().into())])
    }

    /// The view command a click on the face runs.
    pub fn command(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
            Side::Right => "right",
            Side::Left => "left",
            Side::Top => "top",
            Side::Bottom => "bottom",
        }
    }
}

/// FC1 viewCube openMenu: set the side from a model face, and reset, greyed while the side is its default.
pub fn side_menu(side: Side, redefined: bool, viewport: Entity<Viewport>) -> Vec<MenuRow> {
    let key = side.command();
    let name = side.label();
    let v = viewport.clone();
    let set = MenuItem::call(t_with("viewport.cube.setFromFace", &[("side", name.into())]), move |_, cx| {
        v.update(cx, |v, cx| v.begin_cube_pick(key, cx))
    });
    let reset = MenuItem::call(t("viewport.cube.reset"), move |_, cx| {
        viewport.update(cx, |v, cx| v.reset_view_override(key, cx))
    })
    .disabled(!redefined);
    vec![MenuRow::Item(set), MenuRow::Item(reset)]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Body,
    Plate(Side),
    /// An edge or corner nub, by the direction it looks from.
    Nub(Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poly {
    pub part: Part,
    pub points: [Vec2; 4],
    pub depth: f32,
}

/// The cube for a camera whose view matrix turns world into view space by `rot`, back to front, in px of the box.
pub struct Cube {
    pub polys: Vec<Poly>,
    /// The outline's visible edges.
    pub lines: Vec<[Vec2; 2]>,
    /// Each facing plate's centre and how squarely it faces the eye, 0 to 1.
    pub labels: Vec<(Side, Vec2, f32)>,
}

fn project(rot: Mat3, v: Vec3) -> (Vec2, f32) {
    let p = rot * v;
    let k = SIZE / (2. * FRAME);
    (Vec2::new(SIZE / 2. + p.x * k, SIZE / 2. - p.y * k), p.z)
}

/// The two axes a face of normal `n` spans.
fn spans(n: Vec3) -> (Vec3, Vec3) {
    if n.x != 0. {
        (Vec3::Y, Vec3::Z)
    } else if n.y != 0. {
        (Vec3::X, Vec3::Z)
    } else {
        (Vec3::X, Vec3::Y)
    }
}

fn square(rot: Mat3, centre: Vec3, n: Vec3, half: f32, part: Part) -> Option<Poly> {
    if (rot * n).z <= 1e-4 {
        return None;
    }
    let (u, v) = spans(n);
    let c = centre + n * half;
    let at = |a: f32, b: f32| project(rot, c + (u * a + v * b) * half).0;
    Some(Poly { part, points: [at(-1., -1.), at(1., -1.), at(1., 1.), at(-1., 1.)], depth: project(rot, c).1 })
}

fn boxed(rot: Mat3, centre: Vec3, half: f32, part: Part, out: &mut Vec<Poly>) {
    for s in Side::ALL {
        out.extend(square(rot, centre, s.normal(), half, part));
    }
}

pub fn nub_dirs() -> Vec<(Vec3, f32)> {
    let mut out = Vec::new();
    for a in [-1., 1.] {
        for b in [-1., 1.] {
            out.push((Vec3::new(a, b, 0.), EDGE_NUB));
            out.push((Vec3::new(a, 0., b), EDGE_NUB));
            out.push((Vec3::new(0., a, b), EDGE_NUB));
        }
    }
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            for z in [-1., 1.] {
                out.push((Vec3::new(x, y, z), CORNER_NUB));
            }
        }
    }
    out
}

pub fn layout(rot: Mat3) -> Cube {
    let mut body = Vec::new();
    boxed(rot, Vec3::ZERO, BODY / 2., Part::Body, &mut body);
    body.sort_by(|a, b| a.depth.total_cmp(&b.depth));

    let mut lines = Vec::new();
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        let (u, v) = spans(axis);
        for a in [-1., 1.] {
            for b in [-1., 1.] {
                let mid = (u * a + v * b) * HALF;
                let seen = (rot * (u * a)).z > 1e-4 || (rot * (v * b)).z > 1e-4;
                if seen {
                    lines.push([project(rot, mid - axis * HALF).0, project(rot, mid + axis * HALF).0]);
                }
            }
        }
    }

    let mut front = Vec::new();
    let mut labels = Vec::new();
    for s in Side::ALL {
        let n = s.normal();
        if let Some(p) = square(rot, n * (HALF + 0.001 - PLATE / 2.), n, PLATE / 2., Part::Plate(s)) {
            front.push(p);
            labels.push((s, project(rot, n * HALF).0, (rot * n).z.clamp(0., 1.)));
        }
    }
    for (dir, size) in nub_dirs() {
        // FundaCAD 1 depth tests the cube, so a nub on the far side never shows through the body.
        if (rot * dir).z < 0. {
            continue;
        }
        boxed(rot, dir * HALF, size / 2., Part::Nub(dir.normalize()), &mut front);
    }
    front.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    body.extend(front);
    Cube { polys: body, lines, labels }
}

fn inside(p: Vec2, q: &[Vec2; 4]) -> bool {
    let mut sign = 0.;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let c = (b - a).perp_dot(p - a);
        if c.abs() < 1e-6 {
            continue;
        }
        if sign == 0. {
            sign = c.signum();
        } else if c.signum() != sign {
            return false;
        }
    }
    true
}

/// The part under `p` in px of the box, front first. The body between the plates and nubs takes no click.
pub fn hit(cube: &Cube, p: Vec2) -> Option<Part> {
    let part = cube.polys.iter().rev().find(|poly| inside(p, &poly.points))?.part;
    (part != Part::Body).then_some(part)
}

pub fn rotation(cam: &crate::viewport::Camera) -> Mat3 {
    Mat3::from_mat4(cam.view())
}

/// How wide a word on `side` may be, px of the box: its plate straight on, and the turned face once that is narrower.
fn label_room(rot: Mat3, side: Side) -> f32 {
    let (u, v) = spans(side.normal());
    let steepest = (rot * u).y.abs().max((rot * v).y.abs()).max(1e-4);
    let across = (rot * side.normal()).z.abs() / steepest;
    (BODY * SIZE / (2. * FRAME) * across).min(PLATE_W)
}

/// The size of `word` in px of the box, made smaller where it is wider than `room`.
fn label_size(word: &str, facing: f32, room: f32, window: &Window) -> f32 {
    let size = 9. + 2. * facing;
    let run = TextRun { len: word.len(), font: Font { weight: W_SEMIBOLD, ..font(UI_FONT) }, ..Default::default() };
    let width = window.text_system().layout_line(word, px(size), &[run], None).width.as_f32();
    size * (room / width.max(room))
}

#[derive(Debug, Default)]
pub(super) struct CubeState {
    hovered: Option<Part>,
}

impl Shell {
    pub(super) fn view_cube(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let rot = rotation(self.viewport.read(cx).camera());
        let cube = layout(rot);
        let hovered = self.cube.hovered;
        let size = size();
        let k = size / SIZE;
        let redefined: Vec<Side> = {
            let v = self.viewport.read(cx);
            Side::ALL.into_iter().filter(|s| v.view_override(s.command()).is_some()).collect()
        };
        let (face, body, line, ink, hot, hot_ink, nub_hot) =
            (t.raised_2, t.raised, t.line_strong, t.text, t.accent, t.on_accent, t.accent_hot);
        let polys = cube.polys.clone();
        let lines = cube.lines.clone();
        let painted = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let at = |v: Vec2| point(o.x + px(v.x * k), o.y + px(v.y * k));
                let fill = |q: &[Vec2; 4], c: Rgb, window: &mut Window| {
                    let mut path = PathBuilder::fill();
                    path.move_to(at(q[0]));
                    for v in &q[1..] {
                        path.line_to(at(*v));
                    }
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, Hsla::from(c));
                    }
                };
                let mut drawn_lines = false;
                for p in &polys {
                    if p.part != Part::Body && !drawn_lines {
                        drawn_lines = true;
                        for l in &lines {
                            let mut path = PathBuilder::stroke(px(1.));
                            path.move_to(at(l[0]));
                            path.line_to(at(l[1]));
                            if let Ok(path) = path.build() {
                                window.paint_path(path, Hsla::from(line));
                            }
                        }
                    }
                    let lit = hovered == Some(p.part);
                    let c = match p.part {
                        Part::Body => body,
                        Part::Plate(_) if lit => hot,
                        Part::Plate(_) => face,
                        Part::Nub(_) if lit => nub_hot.alpha(NUB_HOVER_OPACITY),
                        Part::Nub(_) => line.alpha(NUB_IDLE_OPACITY),
                    };
                    fill(&p.points, c, window);
                }
            },
        )
        .absolute()
        .size_full();
        let labels = cube.labels.iter().filter(|(_, _, facing)| *facing > 0.3).map(|(side, at, facing)| {
            let lit = hovered == Some(Part::Plate(*side));
            let word = side.label();
            div()
                .absolute()
                .left(px((at.x - LABEL_W / 2.) * k))
                .top(px((at.y - LABEL_H / 2.) * k))
                .w(px(LABEL_W * k))
                .h(px(LABEL_H * k))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(label_size(&word, *facing, label_room(rot, *side), window) * k))
                .font_weight(W_SEMIBOLD)
                .text_color(if lit { hot_ink } else { ink })
                .opacity(((facing - 0.3) / 0.4).clamp(0., 1.))
                .child(word)
                .when(redefined.contains(side), |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(-px(MARK_DROP))
                            .left(px((LABEL_W * k - MARK) / 2.))
                            .size(px(MARK))
                            .rounded_full()
                            .bg(if lit { hot_ink } else { hot }),
                    )
                })
        });
        let local = move |this: &Shell, pos: Point<Pixels>, cx: &App| {
            let b = this.cube_bounds.get();
            let p = Vec2::new((pos.x - b.origin.x) / px(1.), (pos.y - b.origin.y) / px(1.));
            hit(&layout(rotation(this.viewport.read(cx).camera())), p / k)
        };
        div()
            .id("view-cube")
            .debug_selector(|| "view-cube".into())
            .size(px(size))
            .relative()
            .when(hovered.is_some(), |d| d.cursor_pointer())
            .child(painted)
            .children(labels)
            .child({
                let cell = self.cube_bounds.clone();
                canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| {}).absolute().size_full()
            })
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                let part = local(this, e.position, cx);
                if part != this.cube.hovered {
                    this.cube.hovered = part;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over && this.cube.hovered.is_some() {
                    this.cube.hovered = None;
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // The cube keeps the right button whole, so the canvas under it neither orbits nor opens its own menu.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseUpEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(Part::Plate(side)) = local(this, e.position, cx) {
                        let redefined = this.viewport.read(cx).view_override(side.command()).is_some();
                        let rows = side_menu(side, redefined, this.viewport.clone());
                        overlay::open_menu(window, cx, e.position, rows);
                    }
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| match local(this, e.position(), cx) {
                Some(Part::Plate(side)) => commands::run(side.command(), window, cx),
                Some(Part::Nub(dir)) => this.viewport.update(cx, |v, cx| v.look_along(dir, cx)),
                _ => {}
            }))
    }
}
