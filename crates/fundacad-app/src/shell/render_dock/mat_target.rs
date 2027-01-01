//! The line over the foot's buttons that says what Apply dresses, with the switch from picked faces to their bodies,
//! and the one over the fields when an edit there reaches further.

use std::collections::HashSet;

use gpui::*;
use serde_json::Value;

use super::{hint, selected_faces, Targets};
use crate::i18n::{t as t_, t_with};
use crate::items;
use crate::theme::{Theme, FS_SMALL, S_1, S_2, S_4};
use crate::ui::look::Control as _;
use crate::ui::{button::Button, icon, text};
use crate::viewport::{material, Viewport};

/// The document and selection the switch was thrown for, any other selection starts on its faces again.
#[derive(Default)]
struct Whole(Option<(u64, u64)>);

impl Global for Whole {}

fn now(v: &Viewport) -> (u64, u64) {
    (v.opened(), v.selection_revision())
}

fn whole(v: &Viewport, cx: &App) -> bool {
    cx.try_global::<Whole>().is_some_and(|w| w.0 == Some(now(v)))
}

/// The picks as Apply takes them: with the switch on, the picked faces stand for their bodies.
pub(super) fn redirect(
    mut bodies: Vec<String>,
    faces: Vec<(String, u32)>,
    v: &Viewport,
    cx: &App,
) -> (Vec<String>, Vec<(String, u32)>) {
    if faces.is_empty() || !whole(v, cx) {
        return (bodies, faces);
    }
    for (b, _) in faces {
        if !bodies.contains(&b) {
            bodies.push(b);
        }
    }
    (bodies, Vec::new())
}

fn faces_words(n: usize) -> String {
    match n {
        1 => t_("selectionTarget.face"),
        n => t_with("rail.count.face", &[("n", n.into())]),
    }
}

pub(super) fn body_words(v: &Viewport, bodies: &[String]) -> String {
    let [one] = bodies else { return t_with("rail.count.body", &[("n", bodies.len().into())]) };
    if let Some(prop) = crate::viewport::props::find(v.doc(), one) {
        return prop.label();
    }
    let refs: Vec<items::BodyRef> = v.bodies().iter().map(|b| items::BodyRef::of(b)).collect();
    let names = items::body_labels(&refs, |id| v.doc().and_then(|d| items::user_body_name(d, id)));
    names.get(one).cloned().unwrap_or_else(|| one.clone())
}

/// How many bodies and faces wear `id`, None when `target` holds them all or nothing is selected.
pub(super) fn reach(v: &Viewport, target: &Targets, id: &str) -> Option<(usize, usize)> {
    let doc = v.doc().filter(|_| target.n > 0)?;
    let on: HashSet<&str> = target.bodies.iter().map(String::as_str).collect();
    let picked: HashSet<(&str, u32)> = target.faces.iter().map(|(b, f)| (b.as_str(), *f)).collect();
    let wearers = super::wearers(v);
    let ids = wearers.iter().map(String::as_str);
    let worn = material::Worn::new(doc);
    let bodies: Vec<&str> = ids.filter(|b| worn.body(b) == Some(id)).collect();
    let own = doc.get(material::FACE_KEY).and_then(Value::as_object).into_iter().flatten();
    let faces: Vec<(&str, u32)> = own
        .filter(|(_, worn)| worn.as_str() == Some(id))
        .filter_map(|(key, _)| material::parse_face_key(key))
        .filter(|(b, f)| v.has_face(b, *f))
        .collect();
    let further =
        bodies.iter().any(|b| !on.contains(b)) || faces.iter().any(|f| !on.contains(f.0) && !picked.contains(f));
    further.then_some((bodies.len(), faces.len()))
}

/// A field edits the material itself, so all that wears it changes and not only what the line over the tab names.
pub(super) fn reach_line(v: &Viewport, t: &Theme, target: &Targets, id: &str, name: &str) -> Option<AnyElement> {
    let (bodies, faces) = reach(v, target, id)?;
    let counts = [("render.mat.usedBodies", bodies), ("render.mat.usedFaces", faces)];
    let worn: Vec<String> =
        counts.iter().filter(|c| c.1 > 0).map(|&(key, n)| t_with(key, &[("n", n.into())])).collect();
    let words = t_with("render.mat.editReaches", &[("name", name.into()), ("where", worn.join(", ").into())]);
    Some(div().debug_selector(|| format!("rd-mat-reach-{bodies}-{faces}")).child(hint(t, words)).into_any_element())
}

pub(super) fn line(viewport: &Entity<Viewport>, v: &Viewport, t: &Theme, target: &Targets) -> Option<AnyElement> {
    let picked = selected_faces(&v.selection().picks);
    let switched = !picked.is_empty() && target.faces.is_empty();
    let (glyph, words) = match (target.faces.is_empty(), target.bodies.is_empty()) {
        (false, _) => ("face", faces_words(target.n)),
        (true, false) => ("body", body_words(v, &target.bodies)),
        (true, true) => return None,
    };
    let switch = (!picked.is_empty()).then(|| {
        let (id, glyph, label) = if switched {
            let faces = super::face_targets(v, &picked).len();
            ("rd-mat-to-faces", "face", faces_words(faces))
        } else {
            let mut owners: Vec<&str> = picked.iter().map(|f| f.0.as_str()).collect();
            owners.sort_unstable();
            owners.dedup();
            ("rd-mat-to-body", "body", t_with("render.mat.wholeBody", &[("n", owners.len().into())]))
        };
        let vp = viewport.clone();
        div().debug_selector(|| id.into()).flex_none().child(Button::new(id, label).tab_stop().icon(glyph).on_click(
            move |_, _, cx| {
                let at = now(vp.read(cx));
                cx.set_global(Whole((!switched).then_some(at)));
                cx.refresh_windows();
            },
        ))
    });
    Some(
        div()
            .debug_selector(|| "rd-mat-target".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(S_2))
            .pb(px(S_1))
            .child(text(t, FS_SMALL).flex_none().text_color(t.text_mute).child(t_("render.mat.appliesTo")))
            .child(icon(glyph, S_4, t.accent_hot))
            .child(text(t, FS_SMALL).flex_1().min_w_0().truncate().child(words))
            .children(switch)
            .into_any_element(),
    )
}
