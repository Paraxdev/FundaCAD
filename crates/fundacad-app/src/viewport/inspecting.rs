//! What the Inspect family keeps in the view: the open card, Measure's picks, the Section plane, what Isolate kept,
//! the Overhang shading, the centre of mass marker and the engine checks' replies. Only Isolate's eyes are an undo
//! step, the Section plane is saved with the document but is not one.

use glam::Vec3;
use gpui::*;
use serde_json::{Map, Value};

use super::pick::{self, Hit};
use super::Viewport;
use crate::inspect::measure::{self, Probe};
use crate::inspect::section::{self, Section};
use crate::inspect::{draft, isolate, overhang};
use crate::items;
use crate::selection::Pick;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Measure,
    Properties,
    Overhang,
    Draft,
    Interference,
    Printability,
    BedFit,
    Explode,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Busy,
    Done(Map<String, Value>),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    /// An index into `overhang::DIRECTIONS`.
    pub up: usize,
    pub threshold: f32,
}

impl Default for Shade {
    fn default() -> Self {
        Self { up: 0, threshold: 45.0 }
    }
}

#[derive(Default)]
pub struct Inspecting {
    pub card: Option<Card>,
    pub probes: Vec<Probe>,
    /// The face each probe came from, by body id and face index, None for an edge.
    pub probe_faces: Vec<Option<(String, u32)>>,
    pub section: Option<Section>,
    pub(super) cutting: super::section_tool::Cutting,
    /// What Isolate kept, on only while the eyes still match it, see `Viewport::isolated`.
    pub isolate: Option<Vec<String>>,
    /// The view before Isolate framed what it kept, and the view it framed.
    isolate_view: Option<(super::Camera, super::Camera)>,
    pub shade: Shade,
    pub draft: draft::Check,
    /// The next click on a flat face gives the pull direction.
    pub(super) draft_aim: bool,
    pub(super) exploding: super::explode::Exploding,
    memo: sums::Memo,
    pub asked: Option<(Card, Asked)>,
    ticket: u64,
    _task: Option<Task<()>>,
    #[cfg(test)]
    last_ask: Option<(&'static str, Map<String, Value>)>,
}

impl Inspecting {
    /// Measure's picks and the engine checks' replies point at the mesh before, so a new one drops them, a check
    /// still running included.
    pub fn rebuilt(&mut self) {
        self.probes.clear();
        self.probe_faces.clear();
        self.asked = None;
        self.ticket += 1;
    }

    /// A fresh view of a newly opened document, with the cut it was saved with.
    pub fn opened(doc: Option<&Map<String, Value>>) -> Self {
        Self { section: doc.and_then(section::read), ..Self::default() }
    }
}

/// The same pose to within what easing leaves.
pub fn same_view(a: &super::Camera, b: &super::Camera) -> bool {
    let len = a.distance.max(1e-6) * 1e-3;
    (a.distance - b.distance).abs() <= len
        && a.target.distance(b.target) <= len
        && (super::motion::wrap(a.yaw - b.yaw)).abs() < 1e-3
        && (a.pitch - b.pitch).abs() < 1e-3
}

/// Measure's picks after one more: a third starts over.
pub fn add_probe(probes: &mut Vec<Probe>, p: Probe) {
    if probes.len() >= 2 {
        probes.clear();
    }
    probes.push(p);
}

impl Viewport {
    pub fn inspecting(&self) -> &Inspecting {
        &self.inspect
    }

    pub fn open_card(&mut self, card: Option<Card>, cx: &mut Context<Self>) {
        let i = &mut self.inspect;
        if i.card == card {
            return;
        }
        // FundaCAD 1's face colour analyses take turns: the overhang one leaves body colours.
        if matches!(card, Some(Card::Overhang | Card::Draft)) && self.display().body_colors {
            let mut d = self.display().clone();
            d.body_colors = false;
            self.set_display(d, cx);
        }
        self.end_section_aim();
        if card == Some(Card::Measure) {
            self.end_pick_run();
        }
        let i = &mut self.inspect;
        // As FundaCAD 1's measureTool, Measure starts and ends with nothing selected.
        let measure = i.card == Some(Card::Measure) || card == Some(Card::Measure);
        i.card = card;
        i.draft_aim = false;
        i.probes.clear();
        i.probe_faces.clear();
        if i.asked.as_ref().is_some_and(|(c, _)| Some(*c) != card) {
            i.asked = None;
        }
        if measure {
            self.clear_selection(cx);
        }
        cx.notify();
    }

    pub fn set_shade(&mut self, shade: Shade, cx: &mut Context<Self>) {
        self.inspect.shade = shade;
        cx.notify();
    }

    pub fn set_draft(&mut self, check: draft::Check, cx: &mut Context<Self>) {
        self.inspect.draft = check;
        self.inspect.draft_aim = false;
        cx.notify();
    }

    pub fn draft_aiming(&self) -> bool {
        self.inspect.draft_aim && !self.section_aiming() && !self.section_blocked()
    }

    /// Pulls along the selected flat face, or waits for a click on one.
    pub fn aim_draft(&mut self, cx: &mut Context<Self>) {
        if self.draft_aiming() {
            self.inspect.draft_aim = false;
            return cx.notify();
        }
        if self.section_blocked() {
            return self.say(crate::i18n::t("shell.section.blockedTip"), cx);
        }
        if let [face @ Pick::Face { .. }] = self.selection().picks.as_slice() {
            let face = face.clone();
            if self.flat_face(&face) {
                return self.draft_click(Some(face), cx);
            }
        }
        self.end_section_aim();
        self.end_pick_run();
        self.inspect.draft_aim = true;
        cx.notify();
    }

    fn draft_click(&mut self, face: Option<Pick>, cx: &mut Context<Self>) {
        let Some(pick @ Pick::Face { normal, .. }) = &face else { return };
        match self.flat_face(pick) {
            true => {
                let pull = draft::Pull::Face(Vec3::from(*normal).normalize_or(Vec3::Z));
                self.set_draft(draft::Check { pull, ..self.inspect.draft }, cx);
            }
            false => self.say(crate::i18n::t("inspect.draft.curved"), cx),
        }
    }

    pub(super) fn draft_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let aiming = self.draft_aiming();
        if aiming {
            self.inspect.draft_aim = false;
            cx.notify();
        }
        aiming
    }

    /// The document as a save writes it, with the cut shown now, the user's rollback marker in place of the one a
    /// running tool's pick or blend handle origin holds, and without the value an untouched drive opened with or an
    /// added step that has no depth yet.
    pub fn doc_for_save(&self) -> Option<std::borrow::Cow<'_, Map<String, Value>>> {
        if let Some(d) = self.blend_unedited().or_else(|| self.drive_unedited()) {
            let mut d = d.clone();
            fundacad_core::body_ids::settle_edit(self.doc()?, &mut d);
            return Some(std::borrow::Cow::Owned(section::for_save(&d, self.inspect.section.as_ref()).into_owned()));
        }
        if let Some(d) = self.without_empty_depth() {
            return Some(std::borrow::Cow::Owned(section::for_save(&d, self.inspect.section.as_ref()).into_owned()));
        }
        let doc = self.doc()?;
        let Some(held) = self.tool.as_ref().and_then(|t| t.for_save(doc)) else {
            return Some(section::for_save(doc, self.inspect.section.as_ref()));
        };
        Some(std::borrow::Cow::Owned(section::for_save(&held, self.inspect.section.as_ref()).into_owned()))
    }

    /// Puts the document as a save writes it into the fields of an export while an edit runs, since the engine's own
    /// copy may be rolled back to before the edited step.
    pub fn export_whole(&self, fields: &mut Map<String, Value>) {
        if self.tool.is_none() && self.blend.is_none() {
            return;
        }
        if let Some(doc) = self.doc_for_save() {
            fields.insert("document".into(), Value::Object(doc.into_owned()));
        }
    }

    fn body_eyes(&self) -> std::collections::BTreeMap<String, bool> {
        let built: Vec<items::BodyRef> = self.built.iter().map(|b| items::BodyRef::of(b)).collect();
        self.doc().map(|d| items::vis_rows(d, &built, items::Category::Bodies)).unwrap_or_default()
    }

    /// How many bodies Isolate shows, None while it is off.
    pub fn isolated(&self) -> Option<usize> {
        isolate::active(&self.body_eyes(), self.inspect.isolate.as_deref()?)
    }

    /// Isolate `keep`, or with None show every body, as one eye step in the document like the Items browser's.
    pub fn set_isolate(&mut self, keep: Option<Vec<String>>, cx: &mut Context<Self>) {
        let eyes = self.body_eyes();
        let kept = keep
            .as_ref()
            .and_then(|k| super::scene::bodies_box(self.built.iter().filter(|b| k.contains(&b.id)).map(|b| &**b)));
        let (changes, label) = match &keep {
            Some(keep) => (items::show_only(&eyes, keep), "rail.isolate"),
            None => (items::all(eyes.into_keys(), true), "command.showAllBodies"),
        };
        let ends = keep.is_none();
        let before = std::mem::replace(&mut self.inspect.isolate, keep);
        let edited = self.edit_step(
            None,
            Some(crate::i18n::t(label)),
            move |d| items::set_visibility(d, items::Category::Bodies, &changes, &Default::default()),
            cx,
        );
        match edited {
            Err(why) => {
                self.inspect.isolate = before;
                log::info!("isolate was not applied: {why}");
            }
            Ok(_) if ends => self.isolate_ended(super::power::snap(cx)),
            Ok(_) => {
                if let Some(b) = kept {
                    self.frame_isolated(b, cx);
                }
            }
        }
    }

    /// As FundaCAD 1's isolateCamera: Isolate frames what it keeps, remembering the view it came from.
    fn frame_isolated(&mut self, b: (Vec3, Vec3), cx: &mut Context<Self>) {
        let from = self.win.motion.heading().unwrap_or(&self.win.camera).clone();
        let framed = self.framing(from.clone(), b);
        let before = self.inspect.isolate_view.take().map_or(from, |(before, _)| before);
        self.inspect.isolate_view = Some((before, framed.clone()));
        self.fly_to(framed, cx);
    }

    /// Ending Isolate puts the view back, unless it was moved since Isolate framed it.
    fn isolate_ended(&mut self, reduce: bool) {
        let Some((before, framed)) = self.inspect.isolate_view.take() else { return };
        if same_view(self.win.motion.heading().unwrap_or(&self.win.camera), &framed) {
            self.win.motion.fly(&mut self.win.camera, before, reduce);
        }
    }

    /// Isolate also ends when an undo or an eye shows another body, this frame notices.
    pub(super) fn isolate_watch(&mut self, reduce: bool) {
        if self.inspect.isolate_view.is_some() && self.isolated().is_none() {
            self.isolate_ended(reduce);
        }
    }

    /// The nearest hit along a ray that the Section plane keeps, where the parts are drawn.
    pub(super) fn pick_ray(&self, origin: Vec3, dir: Vec3) -> Option<Hit> {
        let key = (origin, dir, self.scene.revision, self.inspect.section);
        if let Some((_, hit)) = self.picking.last_ray.get().filter(|(k, _)| *k == key) {
            return hit;
        }
        let apart = self.apart();
        let hit = match &self.inspect.section {
            Some(s) if s.caps_only => None,
            Some(s) => pick::pick_apart(&self.scene, origin, dir, &apart, |p| s.keeps(p)),
            None => pick::pick_apart(&self.scene, origin, dir, &apart, |_| true),
        };
        self.picking.last_ray.set(Some((key, hit)));
        hit
    }

    pub(super) fn clipped(&self, p: Vec3) -> bool {
        self.inspect.section.as_ref().is_some_and(|s| !s.shows(p))
    }

    pub(super) fn clip_plane(&self) -> Option<[f32; 4]> {
        self.inspect.section.as_ref().map(Section::plane)
    }

    pub(super) fn shade_uniform(&self) -> Option<[f32; 4]> {
        let (d, w) = match self.inspect.card? {
            Card::Overhang => {
                let up = overhang::DIRECTIONS[self.inspect.shade.up.min(5)];
                (overhang::direction(up), self.inspect.shade.threshold)
            }
            Card::Draft => (self.inspect.draft.pull.direction(), -1.0 - self.inspect.draft.least),
            _ => return None,
        };
        Some([d.x, d.y, d.z, w])
    }

    /// Whether a click goes to an Inspect card instead of the selection.
    pub(super) fn inspect_takes_click(&self) -> bool {
        self.inspect.card == Some(Card::Measure) || self.section_aiming() || self.draft_aiming()
    }

    pub(super) fn inspect_click(
        &mut self,
        face: Option<Pick>,
        edge: Option<(usize, usize, Pick)>,
        cx: &mut Context<Self>,
    ) {
        if self.draft_aiming() {
            return self.draft_click(face, cx);
        }
        let (probe, from) = match (edge, face) {
            (Some((bi, ei, _)), _) => {
                (self.picking.lines().get(bi).and_then(|l| l.get(ei)).cloned().and_then(measure::edge_probe), None)
            }
            (None, Some(Pick::Face { body, face, .. })) => (
                self.scene.body_index(&body).and_then(|bi| {
                    let faces = self.scene.run(bi, face).unwrap_or(std::slice::from_ref(&face));
                    let tris = faces.iter().flat_map(|&f| measure::face_triangles(&self.scene.bodies[bi], f));
                    measure::face_probe(tris.collect())
                }),
                Some((body, face)),
            ),
            _ => (None, None),
        };
        let i = &mut self.inspect;
        match probe {
            Some(p) => {
                add_probe(&mut i.probes, p);
                i.probe_faces.truncate(i.probes.len() - 1);
                i.probe_faces.push(from);
            }
            None => {
                i.probes.clear();
                i.probe_faces.clear();
            }
        }
        cx.notify();
    }

    /// The op and fields `ask` was last given, taken.
    #[cfg(test)]
    pub(crate) fn take_last_ask(&mut self) -> Option<(&'static str, Map<String, Value>)> {
        self.inspect.last_ask.take()
    }

    /// Runs an engine check for `card` off the UI thread, a later one replacing it.
    pub fn ask(&mut self, card: Card, op: &'static str, fields: Map<String, Value>, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.inspect.last_ask = Some((op, fields.clone()));
        }
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else {
            self.inspect.asked = Some((card, Asked::Failed(crate::i18n::t("tool.openDocumentFirst"))));
            return cx.notify();
        };
        self.inspect.ticket += 1;
        let ticket = self.inspect.ticket;
        self.inspect.asked = Some((card, Asked::Busy));
        self.inspect._task = Some(cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request_built(op, fields) }).await;
            let _ = this.update(cx, |v, cx| {
                if v.inspect.ticket != ticket {
                    return;
                }
                let reply = match answer {
                    Ok(m) => match m.get("error") {
                        Some(e) => Asked::Failed(
                            e.get("message").and_then(Value::as_str).map_or(e.to_string(), super::refusal::plain),
                        ),
                        None => Asked::Done(m),
                    },
                    Err(r) => Asked::Failed(super::refusal::plain(&r.message)),
                };
                v.inspect.asked = Some((card, reply));
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Measure's picks and the line between them, and the centre of mass marker, over the model.
    pub(super) fn paint_inspect(&self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let project = self.screen();
        let at = |p: Vec3| project(p).map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)));
        let stroke = |pts: Vec<Point<Pixels>>, width: f32, window: &mut Window| {
            if pts.len() < 2 {
                return;
            }
            let mut path = PathBuilder::stroke(px(width));
            path.move_to(pts[0]);
            for p in &pts[1..] {
                path.line_to(*p);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        let dot = |c: Point<Pixels>, r: f32, window: &mut Window| {
            let mut path = PathBuilder::fill();
            for k in 0..12 {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let p = point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
                if k == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        let probes = &self.inspect.probes;
        for p in probes {
            if let Probe::Edge { line, .. } = p {
                stroke(line.iter().filter_map(|q| at(*q)).collect(), 3.0, window);
            }
            if let Some(c) = at(p.point()) {
                dot(c, 3.5, window);
            }
        }
        if let [a, b] = probes.as_slice() {
            let near = measure::closest(a, b);
            if let (Some(pa), Some(pb)) = (at(near.pa), at(near.pb)) {
                stroke(vec![pa, pb], 2.0, window);
                dot(pa, 3.0, window);
                dot(pb, 3.0, window);
            }
        }
        let marked = self.inspect.card == Some(Card::Properties) && self.exploded().is_none();
        let marker = marked.then(|| self.properties().centre_of_mass()).flatten();
        if let Some(c) = marker.and_then(at) {
            stroke(vec![point(c.x - px(8.), c.y), point(c.x + px(8.), c.y)], 2.0, window);
            stroke(vec![point(c.x, c.y - px(8.)), point(c.x, c.y + px(8.))], 2.0, window);
            dot(c, 3.0, window);
        }
    }
}

mod sums;

#[cfg(test)]
#[path = "inspecting_tests.rs"]
mod tests;
