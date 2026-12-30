//! What is selected, as FundaCAD 1's stores/selection.ts and viewport/picking.ts: faces and edges of built bodies,
//! whole bodies, sketches and planes, with the click rules and the filter of the 1, 2 and 3 keys.

#[cfg(test)]
#[path = "click_rules_tests.rs"]
mod tests;

use crate::i18n::tr;
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// `point` is where it was clicked, which a `nearest` selector finds it again by.
    Face {
        body: String,
        face: u32,
        point: [f32; 3],
        normal: [f32; 3],
    },
    /// `dir` the unit direction of a straight edge, None for a curved one.
    Edge {
        body: String,
        edge: u32,
        mid: [f32; 3],
        dir: Option<[f32; 3]>,
    },
    Body {
        body: String,
    },
    Sketch {
        feature: String,
    },
    /// A world plane (XY, XZ, YZ) or a datum plane's feature id.
    Plane {
        id: String,
    },
    /// A closed area of a finished sketch, `point` the world point inside it a feature stores.
    Area {
        sketch: String,
        point: [f64; 3],
    },
}

impl Pick {
    /// Two picks of the same thing, wherever on it they were clicked.
    pub fn same(&self, other: &Pick) -> bool {
        match (self, other) {
            (Pick::Face { body: a, face: f, .. }, Pick::Face { body: b, face: g, .. }) => a == b && f == g,
            (Pick::Edge { body: a, edge: e, .. }, Pick::Edge { body: b, edge: g, .. }) => a == b && e == g,
            _ => self == other,
        }
    }

    pub fn body(&self) -> Option<&str> {
        match self {
            Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Body { body } => Some(body),
            _ => None,
        }
    }

    pub fn kind(&self) -> PickKind {
        match self {
            Pick::Face { .. } => PickKind::Face,
            Pick::Edge { .. } => PickKind::Edge,
            Pick::Body { .. } => PickKind::Body,
            Pick::Sketch { .. } => PickKind::Sketch,
            Pick::Plane { .. } => PickKind::Plane,
            Pick::Area { .. } => PickKind::Area,
        }
    }

    /// The selector a feature stores for a face or an edge, FundaCAD 1's `nearest` form.
    pub fn selector(&self) -> Option<Value> {
        let r = |v: [f32; 3]| v.map(|c| ((c as f64) * 1e4).round() / 1e4 + 0.0);
        match self {
            Pick::Face { body, point, .. } => {
                Some(json!({"kind": "face", "by": "nearest", "point": r(*point), "body": body}))
            }
            Pick::Edge { body, mid, .. } => {
                Some(json!({"kind": "edge", "by": "nearest", "point": r(*mid), "body": body}))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    Face,
    Edge,
    Body,
    Sketch,
    Plane,
    Area,
    /// A spot on a face, as a hole's points.
    Point,
}

impl PickKind {
    pub fn words(self, n: usize) -> String {
        let key = match self {
            PickKind::Face => "rail.count.face",
            PickKind::Edge => "rail.count.edge",
            PickKind::Body => "rail.count.body",
            PickKind::Sketch => "rail.count.sketch",
            PickKind::Plane => "readout.planes",
            PickKind::Area => "rail.count.profile",
            PickKind::Point => "rail.count.point",
        };
        tr!(key, n = n)
    }
}

/// The 1, 2 and 3 keys: what a click in the view takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    Faces,
    Bodies,
    /// The default, FundaCAD 1's "auto" policy: a first click takes the body, a click on a chosen body takes its face.
    #[default]
    Auto,
}

impl Filter {
    pub fn next(self) -> Filter {
        match self {
            Filter::Auto => Filter::Faces,
            Filter::Faces => Filter::Bodies,
            Filter::Bodies => Filter::Auto,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Filter::Faces => "selection.filter.faces",
            Filter::Bodies => "selection.filter.bodies",
            Filter::Auto => "selection.filter.auto",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::t(self.key())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub picks: Vec<Pick>,
}

impl Selection {
    pub fn has(&self, p: &Pick) -> bool {
        self.picks.iter().any(|q| q.same(p))
    }

    pub fn of(&self, kind: PickKind) -> Vec<&Pick> {
        self.picks.iter().filter(|p| p.kind() == kind).collect()
    }

    /// A plain click takes only what it hit, Ctrl or Shift adds it, and Ctrl drops a picked item again, Shift too for
    /// a body. A click on nothing clears unless a modifier is held. Whole bodies and faces or edges never share a
    /// selection, taking one kind drops the other as FundaCAD 1's setSelectionMode does.
    pub fn click(&mut self, pick: Option<Pick>, mods: Mods) {
        self.click_by(pick, mods, Pick::same);
    }

    /// `click` with what counts as the same thing told by `same`.
    pub fn click_by(&mut self, pick: Option<Pick>, mods: Mods, same: impl Fn(&Pick, &Pick) -> bool) {
        let Some(pick) = pick else {
            if !mods.ctrl && !mods.shift {
                self.picks.clear();
            }
            return;
        };
        let held = self.picks.iter().any(|q| same(q, &pick));
        let drops = mods.ctrl || (mods.shift && pick.kind() == PickKind::Body);
        match (mods.ctrl || mods.shift, held) {
            (true, true) if drops => self.picks.retain(|q| !same(q, &pick)),
            (true, true) => {}
            (true, false) => {
                self.unmix(&pick);
                self.picks.push(pick);
            }
            (false, _) => self.picks = vec![pick],
        }
    }

    fn unmix(&mut self, incoming: &Pick) {
        match incoming.kind() {
            PickKind::Body => self.picks.retain(|p| !matches!(p, Pick::Face { .. } | Pick::Edge { .. })),
            PickKind::Face | PickKind::Edge => self.picks.retain(|p| p.kind() != PickKind::Body),
            _ => {}
        }
    }

    /// One line for the status bar, "2 faces, 1 edge", None when empty.
    pub fn describe(&self) -> Option<String> {
        let kinds = [PickKind::Face, PickKind::Edge, PickKind::Body, PickKind::Sketch, PickKind::Plane, PickKind::Area];
        let parts: Vec<String> =
            kinds.into_iter().map(|k| (k, self.of(k).len())).filter(|(_, n)| *n > 0).map(|(k, n)| k.words(n)).collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// Drops picks of bodies the latest build no longer has.
    pub fn retain_bodies(&mut self, alive: impl Fn(&str) -> bool) {
        self.picks.retain(|p| p.body().is_none_or(&alive));
    }
}

/// What a click on the model takes under `filter`, from the face and edge under the cursor. An edge wins over the face
/// it borders, as FundaCAD 1's picking, and under Auto an edge is taken straight away, only a face asks `takes_body`,
/// and not even that once the cursor has `dwelt` on its body.
pub fn resolve(
    filter: Filter,
    sel: &Selection,
    face: Option<Pick>,
    edge: Option<Pick>,
    additive: bool,
    dwelt: bool,
) -> Option<Pick> {
    let body = face.as_ref().or(edge.as_ref()).and_then(|p| p.body()).map(|b| Pick::Body { body: b.to_string() });
    match filter {
        Filter::Faces => edge.or(face),
        Filter::Bodies => body,
        Filter::Auto if edge.is_some() => edge,
        Filter::Auto => match body {
            Some(Pick::Body { body }) if dwelt || !takes_body(sel, &body, additive) => face,
            body => body,
        },
    }
}

/// FundaCAD 1's clickTakes: whether a click on `body` takes it whole rather than the face under the cursor.
pub fn takes_body(sel: &Selection, body: &str, additive: bool) -> bool {
    let whole: Vec<&str> = sel.picks.iter().filter(|p| p.kind() == PickKind::Body).filter_map(Pick::body).collect();
    if !whole.is_empty() {
        return additive || !whole.contains(&body);
    }
    let drilled: Vec<&str> = sel
        .picks
        .iter()
        .filter(|p| matches!(p, Pick::Face { .. } | Pick::Edge { .. }))
        .filter_map(Pick::body)
        .collect();
    !drilled.contains(&body) && !(additive && !drilled.is_empty())
}
