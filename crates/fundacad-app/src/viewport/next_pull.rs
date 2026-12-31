//! A pull that starts while the one before still builds. It waits for that build, then takes hold of what it was
//! pressed on, and carries on to where the pointer is by then.

use std::time::Duration;

use glam::{Vec2, Vec3};
use gpui::{Context, Modifiers, Pixels, Point};

use super::pick::{self, Hit};
use super::select::EdgeReach;
use super::Viewport;
use crate::selection::{Filter, Mods};

/// How often and how long a finished build is asked whether its edges are read.
const ASK: Duration = Duration::from_millis(8);
const ASK_MOST: u32 = 250;
/// How far off on screen the finished build may show what was pressed.
const SAME_PX: f64 = 3.0;

pub(super) struct NextPull {
    at: Point<Pixels>,
    mods: Mods,
    to: Point<Pixels>,
    fine: bool,
    /// Let go already.
    up: bool,
    pub(super) seen: Seen,
    eye: super::camera::Camera,
    asks: u32,
}

/// What the press landed on, as the screen showed it.
#[derive(Clone, Debug)]
pub(super) enum Seen {
    Face { body: String, point: Vec3, normal: Vec3, flat: bool },
    Edge { body: String, point: Vec3 },
}

impl Viewport {
    /// The drag before was let go, its build is not in yet.
    fn pull_builds(&self) -> bool {
        self.push.as_ref().is_some_and(|p| p.released) || self.blend.as_ref().is_some_and(|b| b.is_released())
    }

    /// Keeps a press dragged from `at` to `to` for later while the pull before it builds. True when it took the drag.
    pub(super) fn next_pull_start(&mut self, at: Point<Pixels>, mods: Mods, to: Point<Pixels>, fine: bool) -> bool {
        if !self.pull_builds() || self.tool.is_some() || self.sketch.is_some() {
            return false;
        }
        self.picking.pressed = None;
        self.picking.edge_press = None;
        if self.next_pull.is_none() {
            self.next_pull = self.seen_at(at, mods).map(|seen| NextPull {
                at,
                mods,
                to,
                fine,
                up: false,
                seen,
                eye: self.win.camera.clone(),
                asks: 0,
            });
        }
        true
    }

    /// True while a waiting pull has the pointer.
    pub(super) fn next_pull_move(&mut self, to: Point<Pixels>, held: bool, keys: &Modifiers) -> bool {
        let Some(n) = self.next_pull.as_mut().filter(|n| !n.up) else { return false };
        if held {
            (n.to, n.fine) = (to, keys.shift);
        } else {
            n.up = true;
        }
        held
    }

    pub(super) fn next_pull_release(&mut self) {
        if let Some(n) = self.next_pull.as_mut() {
            n.up = true;
        }
    }

    /// Esc drops the waiting pull alone, the one before is done and stays.
    pub(super) fn next_pull_escape(&mut self) -> bool {
        self.next_pull.take_if(|n| !n.up).is_some()
    }

    pub(super) fn next_pull_held(&self) -> bool {
        self.next_pull.as_ref().is_some_and(|n| !n.up)
    }

    /// Takes the waiting pull up once the build of the one before is on screen. It ends with nothing said where that
    /// build shows something else under the press.
    pub(super) fn next_pull_go(&mut self, cx: &mut Context<Self>) {
        let Some(sent) = self.session.as_ref().map(|s| s.sent).filter(|_| self.next_pull.is_some()) else { return };
        let answered = self.build_seen.failed.as_ref().map(|f| f.0).max(self.build_seen.built);
        if self.push.is_some()
            || self.blend.is_some()
            || answered.max(Some(self.build_seen.stopped)) < Some(sent)
            || self.stream.is_some()
        {
            return;
        }
        if self.next_edges_unread() {
            // The edges are read off the UI thread, and nothing says when that is done.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ASK).await;
                let _ = this.update(cx, |v, cx| v.next_pull_go(cx));
            })
            .detach();
            return;
        }
        let Some(n) = self.next_pull.take() else { return };
        let busy = self.tool.is_some() || self.sketch.is_some() || self.nav.is_some();
        if busy || n.eye != self.win.camera || !self.still_there(&n) {
            return;
        }
        self.picking.pressed = Some((n.at, n.mods));
        self.picking.edge_press = None;
        if !self.edge_drag_move(n.at, n.to, n.mods, n.fine, cx) {
            self.picking.pressed = None;
            self.press(n.at, n.mods.shift, cx);
            self.push_to(n.to, n.fine, cx);
            self.blend_to(n.to, n.fine, cx);
        }
        if n.up {
            self.picking.pressed = None;
            self.release(cx);
        }
        cx.notify();
    }

    fn next_edges_unread(&mut self) -> bool {
        let Some(n) = self.next_pull.as_mut().filter(|n| n.asks < ASK_MOST) else { return false };
        let Seen::Edge { body, .. } = &n.seen else { return false };
        let unread = self.scene.body_index(body).is_some_and(|i| self.scene.bodies[i].sharpness().is_none());
        n.asks += u32::from(unread);
        unread
    }

    fn still_there(&self, n: &NextPull) -> bool {
        let near = |p: Vec3| SAME_PX * self.mm_per_px(p);
        match &n.seen {
            Seen::Edge { body, point } => self
                .scene
                .body_index(body)
                .zip(self.next_edge(n.at))
                .is_some_and(|(b, (bi, p))| b == bi && f64::from(p.distance(*point)) <= near(*point)),
            Seen::Face { body, point, normal, flat } => {
                let (o, d) = self.ray_at(n.at);
                let Some(hit) = self.pick_ray(o, d) else { return false };
                let now = super::drag::flat(&self.scene.bodies[hit.body], hit.face, hit.normal);
                self.scene.bodies[hit.body].source.id == *body
                    && now == *flat
                    && match flat {
                        true => {
                            hit.normal.dot(*normal) > 0.999
                                && f64::from((hit.point - *point).dot(*normal).abs()) <= near(*point)
                        }
                        false => hit.normal.dot(*normal) > 0.9,
                    }
            }
        }
    }

    /// What the press is on, None for a press beside the model or on what no drag pulls.
    fn seen_at(&self, at: Point<Pixels>, mods: Mods) -> Option<Seen> {
        let edges = crate::prefs::direct_edit::edge_drag()
            && self.picking.filter != Filter::Bodies
            && super::edge_drag::may_start(false, mods);
        if let Some((bi, point)) = self.next_edge(at).filter(|(_, p)| edges && !self.moves(*p)) {
            return Some(Seen::Edge { body: self.scene.bodies[bi].source.id.clone(), point });
        }
        // An edge at the rim of the model is pressed from beside it too.
        let around = (0..8).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * 6.0);
        let probes = std::iter::once(Vec2::ZERO).chain(around.filter(|_| edges));
        let hit = probes.into_iter().find_map(|by| self.shown_hit(super::edge_drag::beside(at, by)))?;
        let body = &self.scene.bodies[hit.body];
        Some(Seen::Face {
            body: body.source.id.clone(),
            point: hit.point,
            normal: hit.normal,
            flat: super::drag::flat(body, hit.face, hit.normal),
        })
    }

    fn next_edge(&self, at: Point<Pixels>) -> Option<(usize, Vec3)> {
        let (bi, ei, _) = self.picks_at(at, EdgeReach::View).1?;
        let body = &self.scene.bodies[bi];
        // Fresh from a build its edges are not read yet, the finished one tells then.
        let unread = body.sharpness().is_none() && !body.source.edges.smooth.contains(&(ei as u32));
        let spot = (unread || self.edge_drags(bi, ei)).then(|| self.edge_spot(bi, ei, self.local(at))).flatten()?;
        Some((bi, spot.0))
    }

    /// How far the screen shows the pushed cap from where its mesh has it.
    fn cap_ahead(&self) -> Option<(&super::Push, Vec3)> {
        let p = self.push.as_ref().filter(|p| !p.lost)?;
        let ahead = p.target_plane() - p.mesh_plane;
        (ahead.abs() > self.radius * 1e-5).then(|| (p, p.axis * ahead))
    }

    /// Whether `point` of the mesh rides with the pushed cap.
    fn moves(&self, point: Vec3) -> bool {
        self.cap_ahead().is_some_and(|(p, _)| (point.dot(p.axis) - p.mesh_plane).abs() < self.radius * 1e-3)
    }

    /// `pick_ray` on what is on screen, the pushed cap where its value puts it.
    fn shown_hit(&self, at: Point<Pixels>) -> Option<Hit> {
        let (o, d) = self.ray_at(at);
        let Some((p, ahead)) = self.cap_ahead() else { return self.pick_ray(o, d) };
        let (body, bi) = (self.scene.bodies.get(p.mask_body)?, p.mask_body);
        let vertices: Vec<super::scene::Vertex> = body
            .vertices
            .iter()
            .zip(&p.mask)
            .map(|(v, m)| super::scene::Vertex { position: (v.position() + ahead * *m).into(), ..*v })
            .collect();
        let keep = |q: Vec3| !self.clipped(q);
        let other = pick::pick_where(&self.scene, o, d, |i| i != bi, keep);
        let limit = other.map_or(f32::INFINITY, |h| (h.point - o).dot(d));
        let Some(t) = super::bvh::nearest_brute(&vertices, &body.indices, o, d, limit, &keep) else { return other };
        let v = &vertices[body.indices[t.tri as usize * 3] as usize];
        Some(Hit { body: bi, face: v.face, point: o + d * t.t, normal: v.normal() })
    }
}
