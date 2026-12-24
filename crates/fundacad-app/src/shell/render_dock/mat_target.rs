//! The line over the Material tab that says what Apply dresses, with the switch from picked faces to their bodies.

use gpui::*;

use super::{selected_faces, Targets};
use crate::i18n::{t as t_, t_with};
use crate::items;
use crate::theme::{Theme, FS_SMALL, S_1, S_2, S_3, S_4};
use crate::ui::look::Control as _;
use crate::ui::{button::Button, icon, text};
use crate::viewport::Viewport;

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

fn body_words(v: &Viewport, bodies: &[String]) -> String {
    let [one] = bodies else { return t_with("rail.count.body", &[("n", bodies.len().into())]) };
    let refs: Vec<items::BodyRef> = v.bodies().iter().map(|b| items::BodyRef::of(b)).collect();
    let names = items::body_labels(&refs, |id| v.doc().and_then(|d| items::user_body_name(d, id)));
    names.get(one).cloned().unwrap_or_else(|| one.clone())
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
        div().debug_selector(|| id.into()).flex_none().child(Button::new(id, label).icon(glyph).on_click(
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
            .px(px(S_3))
            .py(px(S_1))
            .border_b_1()
            .border_color(t.line)
            .child(text(t, FS_SMALL).flex_none().text_color(t.text_mute).child(t_("render.mat.appliesTo")))
            .child(icon(glyph, S_4, t.accent_hot))
            .child(text(t, FS_SMALL).flex_1().min_w_0().truncate().child(words))
            .children(switch)
            .into_any_element(),
    )
}
