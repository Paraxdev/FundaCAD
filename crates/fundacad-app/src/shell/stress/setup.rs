//! FundaCAD 1's StressSetupStep.vue and StressMaterialFields.vue. FundaCAD 2 has no select, so each choice is a row of
//! chips.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::tooltip::Tooltip;

use super::model::{
    face_count_label, preset, Axis, Direction, LoadKind, Setup, SupportKind, CUSTOM, GRAVITY_COLOR, LOAD_COLOR,
    MATERIALS,
};
use super::{caption, Key, StressPanel, Target};
use crate::shell::inspect::{button, choice, swatch};
use crate::shell::view_controls::units::display_round;
use crate::shell::view_controls::widgets;
use crate::theme::{Theme, FS_SMALL, R_MD, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{icon, icon_button, text};

const LABEL_W: f32 = 92.;
const NUM_W: f32 = 72.;
const XYZ_W: f32 = 56.;

fn chips() -> Div {
    div().flex().flex_wrap().gap(px(S_1))
}

/// `.stress-field`: a label and its control on one line.
fn labelled(t: &Theme, label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_h(px(28.))
        .child(text(t, FS_SMALL).w(px(LABEL_W)).flex_none().text_color(t.text_mute).child(label.to_string()))
}

/// `.stress-item`: one support or load.
fn item(t: &Theme) -> Div {
    div().flex().flex_col().gap(px(S_1)).p(px(S_2)).rounded(px(R_MD)).squircle().border_1().border_color(t.control_edge)
}

fn n(v: f64) -> String {
    format!("{}", display_round(v))
}

impl StressPanel {
    pub(super) fn setup_step(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let s = self.setup.clone().unwrap_or_else(|| Setup::new(None));
        let mut col = div().flex().flex_col().gap(px(S_2));

        col = col.child(self.body_row(t, &s, cx));

        col = col.child(caption(t, "Supports", Some(s.supports.len())));
        let many = s.supports.len() > 1;
        for (i, x) in s.supports.iter().enumerate() {
            let id = x.id;
            let mut kinds = chips();
            for k in SupportKind::ALL {
                kinds = kinds.child(
                    choice(t, format!("stress-support-{id}-{}", k.word()), k.label(), x.kind == k)
                        .tooltip(move |window, cx| Tooltip::new(k.hint()).build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit(|s| s.supports.iter_mut().filter(|x| x.id == id).for_each(|x| x.kind = k), cx)
                        })),
                );
            }
            let head = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(swatch(x.kind.color()))
                .child(text(t, FS_SMALL).flex_1().font_weight(W_SEMIBOLD).child(format!("Support {}", i + 1)))
                .when(many, |d| {
                    d.child(
                        icon_button(t, format!("stress-remove-support-{id}"), "close", 22., 12., t.text_mute)
                            .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.remove_support(id), cx))),
                    )
                });
            col = col.child(item(t).child(head).child(kinds).child(self.faces_row(
                t,
                face_count_label(&x.faces, x.spots.len()),
                Target::Support(id),
                x.spots.len(),
                window,
                cx,
            )));
        }
        col = col.child(self.add_button(t, "stress-add-support", "Add support", cx, |s| s.add_support()));

        col = col.child(caption(t, "Loads", Some(s.loads.len())));
        for (i, l) in s.loads.iter().enumerate() {
            col = col.child(self.load_item(t, i, l, window, cx));
        }
        col = col.child(self.add_button(t, "stress-add-load", "Add load", cx, |s| s.add_load()));

        col = col.child(self.weight_row(t, &s, cx));

        col = col.child(caption(t, "Material", None));
        col = col.child(self.material(t, &s, window, cx));

        let open = self.more_open;
        col = col.child(
            div()
                .id("stress-more")
                .flex()
                .items_center()
                .gap(px(S_1))
                .cursor_pointer()
                .child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_dim))
                .child(text(t, FS_SMALL).text_color(t.text_dim).child("More options"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.more_open = !this.more_open;
                    cx.notify();
                })),
        );
        if open {
            col = col
                .child(labelled(t, "Mesh size").child(self.field(t, Key::Size, Some("mm"), NUM_W, window, cx)))
                .child(text(t, FS_SMALL).text_color(t.text_mute).child("Smaller is finer and slower."));
        }
        if let Some(e) = &self.error {
            col = col.child(text(t, FS_SMALL).text_color(t.error.mix(0.6, t.text)).child(e.clone()));
        }
        col
    }

    fn body_row(&self, t: &Theme, s: &Setup, cx: &mut Context<Self>) -> Div {
        let bodies: Vec<(String, String)> = self
            .viewport
            .read(cx)
            .bodies()
            .iter()
            .map(|b| (b.id.clone(), if b.name.is_empty() { b.id.clone() } else { b.name.clone() }))
            .collect();
        let mut row = chips();
        for (id, name) in &bodies {
            let on = s.body.as_deref() == Some(id.as_str());
            let pick = id.clone();
            row = row.child(choice(t, format!("stress-body-{id}"), name.clone(), on).when(!self.running, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let pick = pick.clone();
                    this.edit(move |s| s.body = Some(pick), cx)
                }))
            }));
        }
        if let Some(b) = s.body.as_ref().filter(|b| !bodies.iter().any(|(id, _)| id == *b)) {
            row = row
                .child(choice(t, "stress-body-missing", format!("{b} (not on the current model)"), true).opacity(0.45));
        }
        if bodies.is_empty() && s.body.is_none() {
            row = row.child(text(t, FS_SMALL).text_color(t.text_mute).child("No bodies yet"));
        }
        div()
            .flex()
            .items_start()
            .gap(px(S_2))
            .child(text(t, FS_SMALL).w(px(LABEL_W)).flex_none().pt(px(S_1)).text_color(t.text_mute).child("Body"))
            .child(row.flex_1().min_w_0())
    }

    /// `.stress-faces` and the row's spots, each with its radius.
    fn faces_row(
        &mut self,
        t: &Theme,
        label: String,
        target: Target,
        spots: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = match target {
            Target::Support(id) => format!("support-{id}"),
            Target::Load(id) => format!("load-{id}"),
        };
        let placing = self.placing == Some(target);
        let actions = div()
            .flex()
            .gap(px(S_1))
            .child(
                button(
                    t,
                    format!("stress-place-{name}"),
                    if placing { "Placing\u{2026}" } else { "Click on body" },
                    false,
                )
                .when(placing, |b| b.border_color(t.accent).bg(t.accent_wash))
                .tooltip(|window, cx| Tooltip::new("Click the body to place a spot").build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.place(target, cx))),
            )
            .child(
                button(t, format!("stress-set-{name}"), "Use selected faces", false)
                    .on_click(cx.listener(move |this, _, _, cx| this.use_selected(target, cx))),
            );
        let mut col = div().flex().flex_col().gap(px(S_1)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(S_2))
                .child(text(t, FS_SMALL).text_color(t.text_mute).child(label))
                .child(actions),
        );
        for k in 0..spots {
            col = col.child(
                labelled(t, &format!("Spot {}", k + 1))
                    .child(self.field(t, Key::Radius(target, k), Some("mm"), NUM_W, window, cx))
                    .child(div().flex_1())
                    .child(
                        icon_button(t, format!("stress-remove-spot-{name}-{k}"), "close", 22., 12., t.text_mute)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_spot(target, k, cx))),
                    ),
            );
        }
        col
    }

    fn add_button(
        &self,
        t: &Theme,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        f: fn(&mut Setup),
    ) -> impl IntoElement {
        div().flex().child(
            widgets::wide(t, id, Some("plus"), label, true)
                .on_click(cx.listener(move |this, _, _, cx| this.edit(f, cx))),
        )
    }

    fn load_item(
        &mut self,
        t: &Theme,
        i: usize,
        l: &super::model::Load,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = l.id;
        let set = move |this: &mut StressPanel, cx: &mut Context<StressPanel>, f: &dyn Fn(&mut super::model::Load)| {
            this.edit(|s| s.loads.iter_mut().filter(|l| l.id == id).for_each(f), cx)
        };
        let mut kinds = chips();
        for (k, label) in [(LoadKind::Force, "Force"), (LoadKind::Pressure, "Pressure")] {
            kinds = kinds.child(
                choice(t, format!("stress-load-{id}-{label}"), label, l.kind == k)
                    .on_click(cx.listener(move |this, _, _, cx| set(this, cx, &|l| l.kind = k))),
            );
        }
        let head = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(swatch(LOAD_COLOR))
            .child(text(t, FS_SMALL).flex_1().font_weight(W_SEMIBOLD).child(format!("Load {}", i + 1)))
            .child(
                icon_button(t, format!("stress-remove-load-{id}"), "close", 22., 12., t.text_mute)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.remove_load(id), cx))),
            );
        let mut el = item(t).child(head).child(kinds).child(self.faces_row(
            t,
            face_count_label(&l.faces, l.spots.len()),
            Target::Load(id),
            l.spots.len(),
            window,
            cx,
        ));
        match l.kind {
            LoadKind::Force => {
                el = el.child(labelled(t, "Force").child(self.field(t, Key::Force(id), Some("N"), NUM_W, window, cx)));
                let mut dirs = chips();
                for d in Direction::all() {
                    dirs = dirs.child(
                        choice(t, format!("stress-load-{id}-dir-{}", d.word()), d.label(), l.direction == d)
                            .on_click(cx.listener(move |this, _, _, cx| set(this, cx, &|l| l.direction = d))),
                    );
                }
                el = el.child(dirs);
                if l.direction == Direction::Custom {
                    let mut xyz = labelled(t, "X, Y, Z");
                    for k in 0..3 {
                        xyz = xyz.child(self.field(t, Key::Custom(id, k), None, XYZ_W, window, cx));
                    }
                    el = el.child(xyz);
                }
            }
            LoadKind::Pressure => {
                el = el.child(labelled(t, "Pressure").child(self.field(
                    t,
                    Key::Pressure(id),
                    Some("MPa"),
                    NUM_W,
                    window,
                    cx,
                )));
            }
        }
        el
    }

    fn weight_row(&self, t: &Theme, s: &Setup, cx: &mut Context<Self>) -> Div {
        let on = s.gravity.on;
        let toggle =
            widgets::toggle(t, "stress-gravity", "Own weight", on, true).on_click(cx.listener(|this, _, _, cx| {
                this.edit(|s| s.gravity.on = !s.gravity.on, cx);
            }));
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .pt(px(S_3))
            .child(div().flex().items_center().gap(px(S_2)).child(swatch(GRAVITY_COLOR)).child(toggle.flex_1()));
        if on {
            let mut dirs = chips();
            for a in Axis::ALL {
                dirs = dirs.child(
                    choice(t, format!("stress-gravity-{}", a.word()), a.label(), s.gravity.direction == a)
                        .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.gravity.direction = a, cx))),
                );
            }
            col = col.child(dirs);
        }
        col
    }

    fn material(&mut self, t: &Theme, s: &Setup, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut row = chips();
        for name in MATERIALS.iter().map(|m| m.name).chain([CUSTOM]) {
            row = row.child(
                choice(t, format!("stress-material-{name}"), name, s.material == name)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.material = name.to_string(), cx))),
            );
        }
        let mut col = div().flex().flex_col().gap(px(S_1)).child(row);
        match preset(&s.material) {
            Some(p) => {
                col = col.child(text(t, FS_SMALL).text_color(t.text_mute).child(format!(
                    "E {} MPa, \u{3bd} {}, yield {} MPa, {} g/cm\u{b3}",
                    n(p.e),
                    p.nu,
                    n(p.yield_),
                    n(p.density)
                )));
            }
            None => {
                col = col
                    .child(labelled(t, "E").child(self.field(t, Key::E, Some("MPa"), NUM_W, window, cx)))
                    .child(labelled(t, "Poisson's ratio").child(self.field(t, Key::Nu, None, NUM_W, window, cx)))
                    .child(labelled(t, "Yield").child(self.field(t, Key::Yield, Some("MPa"), NUM_W, window, cx)))
                    .child(labelled(t, "Density").child(self.field(
                        t,
                        Key::Density,
                        Some("g/cm\u{b3}"),
                        NUM_W,
                        window,
                        cx,
                    )));
            }
        }
        col
    }
}
