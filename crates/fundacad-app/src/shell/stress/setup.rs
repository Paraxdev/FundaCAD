//! FundaCAD 1's StressSetupStep.vue and StressMaterialFields.vue.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::model::{
    face_count_label, made_label, material_label, materials, preset, Axis, Detail, Direction, Layers, LoadKind, Setup,
    SupportKind, GRAVITY_COLOR, LOAD_COLOR,
};
use super::{caption, Key, StressPanel, Target};
use crate::i18n::{t as tx, tr};
use crate::motion::{hover_wash, Transition, Wash};
use crate::overlay::{open_menu, MenuItem, MenuRow};
use crate::shell::inspect::{action, swatch};
use crate::shell::items::picker;
use crate::shell::view_controls::units::display_round;
use crate::shell::view_controls::widgets;
use crate::theme::{Theme, FS_SMALL, R_MD, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{compact, icon, icon_button, text};
use fundacad_core::stress_materials::{Made, StressMaterial, BRITTLE};

const LABEL_W: f32 = 92.;
const NUM_W: f32 = 72.;
const XYZ_W: f32 = 56.;
const KIND_W: f32 = 104.;

/// One choice of a select: its value, its label and whether it can be picked.
type Opt<T> = (T, SharedString, bool);

fn opts<T>(it: impl IntoIterator<Item = (T, impl Into<SharedString>)>) -> Vec<Opt<T>> {
    it.into_iter().map(|(v, l)| (v, l.into(), true)).collect()
}

/// `.stress-field`: a label and its control on one line.
fn labelled(t: &Theme, label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_h(px(compact::press(28.)))
        .child(text(t, FS_SMALL).w(px(LABEL_W)).flex_none().text_color(t.text_mute).child(label.to_string()))
}

/// `.stress-item`: one support or load.
fn item(t: &Theme, id: String) -> Transition<Stateful<Div>> {
    let selector = id.clone();
    let row = div()
        .id(id.clone())
        .debug_selector(move || selector)
        .flex()
        .flex_col()
        .gap(px(S_1))
        .p(px(S_2))
        .rounded(px(R_MD))
        .squircle()
        .border_1()
        .border_color(t.control_edge);
    hover_wash(SharedString::from(format!("{id}-wash")), row, Wash::default().edge(t.accent))
}

fn n(v: f64) -> String {
    format!("{}", display_round(v))
}

/// A preset's figures in one line.
fn figures(m: &StressMaterial) -> String {
    let kind = match m.strength {
        None => "none",
        Some(_) if m.elongation < BRITTLE => "breaks",
        Some(_) => "yields",
    };
    tr!(
        "stress.setup.figures",
        e = n(m.e),
        nu = m.nu.to_string(),
        kind = kind,
        strength = n(m.strength.unwrap_or(0.)),
        density = n(m.density),
    )
}

impl StressPanel {
    /// FundaCAD 1's Select: a field showing the current choice that opens the list under the pointer.
    #[allow(clippy::too_many_arguments)]
    fn select<T: Clone + PartialEq + 'static>(
        &self,
        t: &Theme,
        id: impl Into<ElementId>,
        options: Vec<Opt<T>>,
        current: Option<T>,
        live: bool,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Setup, T) + Clone + 'static,
    ) -> Stateful<Div> {
        let label = options
            .iter()
            .find(|o| Some(&o.0) == current.as_ref())
            .map_or_else(|| SharedString::from(tx("stress.setup.choose")), |o| o.1.clone());
        let panel = cx.entity().downgrade();
        picker(t, id, label).when(!live, |d| d.opacity(0.45)).when(live, |d| {
            d.cursor_pointer().on_click(move |e, window, cx| {
                let rows = options
                    .iter()
                    .map(|(v, l, on)| {
                        let (panel, pick, value) = (panel.clone(), pick.clone(), v.clone());
                        let mut item = MenuItem::call(l.clone(), move |_, cx| {
                            let (pick, value) = (pick.clone(), value.clone());
                            let _ = panel.update(cx, |p, cx| p.edit(move |s| pick(s, value), cx));
                        });
                        item.checked = Some(Some(v) == current.as_ref());
                        item.disabled = !on;
                        MenuRow::Item(item)
                    })
                    .collect();
                open_menu(window, cx, e.position(), rows);
            })
        })
    }

    pub(super) fn setup_step(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let s = self.setup.clone().unwrap_or_else(|| Setup::new(None));
        let mut col = div().flex().flex_col().gap(px(S_2));

        col = col.child(self.body_row(t, &s, cx));
        col = col.child(self.material(t, &s, window, cx));

        col = col.child(caption(t, &tx("stress.setup.supports"), Some(s.supports.len())));
        let many = s.supports.len() > 1;
        for (i, x) in s.supports.iter().enumerate() {
            let id = x.id;
            let hint = x.kind.hint();
            let kind = self
                .select(
                    t,
                    format!("stress-support-{id}-kind"),
                    opts(SupportKind::ALL.map(|k| (k, k.label()))),
                    Some(x.kind),
                    true,
                    cx,
                    move |s, k| s.supports.iter_mut().filter(|x| x.id == id).for_each(|x| x.kind = k),
                )
                .w(px(KIND_W))
                .tooltip(crate::ui::tooltip::text(hint));
            let head = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(swatch(x.kind.color()))
                .child(text(t, FS_SMALL).flex_1().font_weight(W_SEMIBOLD).child(tr!("stress.setup.support", i = i + 1)))
                .child(kind)
                .when(many, |d| {
                    d.child(
                        icon_button(t, format!("stress-remove-support-{id}"), "close", 22., 12., t.text_mute)
                            .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.remove_support(id), cx))),
                    )
                });
            let target = Target::Support(id);
            col = col.child(
                item(t, format!("stress-support-{id}"))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| this.light_row(target, *on, cx)))
                    .child(head)
                    .child(self.faces_row(
                        t,
                        face_count_label(&x.faces, x.spots.len()),
                        target,
                        x.spots.len(),
                        window,
                        cx,
                    )),
            );
        }
        col = col
            .child(self.add_button(t, "stress-add-support", &tx("stress.setup.addSupport"), cx, |s| s.add_support()));

        col = col.child(caption(t, &tx("stress.setup.loads"), Some(s.loads.len())));
        for (i, l) in s.loads.iter().enumerate() {
            col = col.child(self.load_item(t, i, l, window, cx));
        }
        col = col.child(self.add_button(t, "stress-add-load", &tx("stress.setup.addLoad"), cx, |s| s.add_load()));

        col = col.child(self.weight_row(t, &s, cx));

        let open = self.more_open;
        col = col.child(
            div()
                .id("stress-more")
                .flex()
                .items_center()
                .gap(px(S_1))
                .cursor_pointer()
                .child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_dim))
                .child(text(t, FS_SMALL).text_color(t.text_dim).child(tx("stress.setup.more")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.more_open = !this.more_open;
                    cx.notify();
                })),
        );
        if open {
            let detail = self
                .select(
                    t,
                    "stress-detail",
                    opts(Detail::ALL.map(|d| (d, d.label()))),
                    Some(s.detail),
                    true,
                    cx,
                    |s, d| s.detail = d,
                )
                .flex_1()
                .min_w_0()
                .tooltip(crate::ui::tooltip::text(tx("stress.setup.meshDetailTip")));
            col = col
                .child(labelled(t, &tx("stress.setup.meshDetail")).child(detail))
                .child(text(t, FS_SMALL).text_color(t.text_mute).child(tx("stress.setup.meshHint")))
                .child(labelled(t, &tx("stress.setup.meshSize")).child(self.field(
                    t,
                    Key::Size,
                    Some("mm"),
                    NUM_W,
                    window,
                    cx,
                )))
                .child(text(t, FS_SMALL).text_color(t.text_mute).child(tx("stress.setup.meshSizeHint")));
        }
        col
    }

    fn body_row(&self, t: &Theme, s: &Setup, cx: &mut Context<Self>) -> Div {
        let mut options: Vec<Opt<Option<String>>> = vec![(None, tx("stress.setup.choose").into(), true)];
        for b in self.viewport.read(cx).bodies() {
            let name = if b.name.is_empty() { b.id.clone() } else { b.name.clone() };
            options.push((Some(b.id.clone()), name.into(), true));
        }
        if let Some(b) = s.body.as_ref().filter(|b| !options.iter().any(|o| o.0.as_ref() == Some(*b))) {
            options.push((Some(b.clone()), tr!("stress.setup.bodyGone", body = b).into(), false));
        }
        let pick = self
            .select(t, "stress-body", options, Some(s.body.clone()), !self.running, cx, |s, b| s.set_body(b))
            .flex_1()
            .min_w_0();
        labelled(t, &tx("stress.setup.body")).child(pick)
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
            .flex_wrap()
            .gap(px(S_1))
            .child(
                action(
                    t,
                    format!("stress-place-{name}"),
                    "datumPoint",
                    if placing { tx("stress.setup.placing") } else { tx("stress.setup.clickOnBody") },
                    false,
                )
                .when(placing, |b| b.border_color(t.accent).bg(t.accent_wash))
                .tooltip(crate::ui::tooltip::text(tx("stress.setup.clickOnBodyTip")))
                .on_click(cx.listener(move |this, _, _, cx| this.place(target, cx))),
            )
            .child(
                action(t, format!("stress-set-{name}"), "select-all", tx("stress.setup.useSelected"), false)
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
                labelled(t, &tr!("stress.setup.spotN", k = k + 1))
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
        label: &str,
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
    ) -> Transition<Stateful<Div>> {
        let id = l.id;
        let target = Target::Load(id);
        let kind = self
            .select(
                t,
                format!("stress-load-{id}-kind"),
                opts([(LoadKind::Force, tx("stress.setup.force")), (LoadKind::Pressure, tx("stress.setup.pressure"))]),
                Some(l.kind),
                true,
                cx,
                move |s, k| s.loads.iter_mut().filter(|l| l.id == id).for_each(|l| l.kind = k),
            )
            .w(px(KIND_W));
        let head = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(swatch(LOAD_COLOR))
            .child(text(t, FS_SMALL).flex_1().font_weight(W_SEMIBOLD).child(tr!("stress.setup.load", i = i + 1)))
            .child(kind)
            .child(
                icon_button(t, format!("stress-remove-load-{id}"), "close", 22., 12., t.text_mute)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit(|s| s.remove_load(id), cx))),
            );
        let mut el = item(t, format!("stress-load-{id}"))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.light_row(target, *on, cx)))
            .child(head)
            .child(self.faces_row(t, face_count_label(&l.faces, l.spots.len()), target, l.spots.len(), window, cx));
        match l.kind {
            LoadKind::Force => {
                let direction = self
                    .select(
                        t,
                        format!("stress-load-{id}-dir"),
                        opts(Direction::all().map(|d| (d, d.label()))),
                        Some(l.direction),
                        true,
                        cx,
                        move |s, d| s.loads.iter_mut().filter(|l| l.id == id).for_each(|l| l.direction = d),
                    )
                    .flex_1()
                    .min_w_0()
                    .tooltip(crate::ui::tooltip::text(tx("stress.setup.direction")));
                el = el.child(
                    labelled(t, &tx("stress.setup.force"))
                        .child(self.field(t, Key::Force(id), Some("N"), NUM_W, window, cx))
                        .child(direction),
                );
                if l.direction == Direction::Custom {
                    let mut xyz = labelled(t, &tx("stress.setup.xyz"));
                    for k in 0..3 {
                        xyz = xyz.child(self.field(t, Key::Custom(id, k), None, XYZ_W, window, cx));
                    }
                    el = el.child(xyz);
                }
            }
            LoadKind::Pressure => {
                el = el.child(labelled(t, &tx("stress.setup.pressure")).child(self.field(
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
        let toggle = widgets::toggle(t, "stress-gravity", tx("stress.setup.ownWeight"), on, true).on_click(
            cx.listener(|this, _, _, cx| {
                this.edit(|s| s.gravity.on = !s.gravity.on, cx);
            }),
        );
        let direction = self
            .select(
                t,
                "stress-gravity-dir",
                opts(Axis::ALL.map(|a| (a, a.label()))),
                Some(s.gravity.direction),
                true,
                cx,
                |s, a| s.gravity.direction = a,
            )
            .w(px(KIND_W))
            .tooltip(crate::ui::tooltip::text(tx("stress.setup.whichWayDown")));
        div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .pt(px(S_3))
            .child(swatch(GRAVITY_COLOR))
            .child(toggle.flex_1())
            .when(on, |d| d.child(direction))
    }

    /// How the part is made, then what it is made of, and for a printed one which way its layers stack.
    fn material(&mut self, t: &Theme, s: &Setup, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let made = s.made_shown();
        let ways = self
            .select(t, "stress-made", opts(Made::ALL.map(|m| (m, made_label(m)))), made, true, cx, |s, m| s.set_made(m))
            .flex_1()
            .min_w_0();
        let pick = self
            .select(
                t,
                "stress-material",
                opts(materials(made).into_iter().map(|m| (m.to_string(), material_label(m)))),
                Some(s.material.clone()),
                made.is_some(),
                cx,
                move |s, m| {
                    s.made = made;
                    s.material = m;
                },
            )
            .flex_1()
            .min_w_0();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .child(labelled(t, &tx("stress.setup.made")).child(ways))
            .child(labelled(t, &tx("stress.setup.material")).child(pick));
        match preset(&s.material) {
            Some(p) => col = col.child(text(t, FS_SMALL).text_color(t.text_mute).child(figures(p))),
            None => {
                for (key, label, unit) in [
                    (Key::E, tx("stress.setup.stiffness"), Some("MPa")),
                    (Key::Nu, tx("stress.setup.poisson"), None),
                    (Key::Yield, tx("stress.setup.strength"), Some("MPa")),
                    (Key::Elongation, tx("stress.setup.elongation"), Some("%")),
                    (Key::Density, tx("stress.setup.density"), Some("g/cm\u{b3}")),
                ] {
                    let tip = match key {
                        Key::Yield => Some("stress.setup.strengthTip"),
                        Key::Elongation => Some("stress.setup.elongationTip"),
                        _ => None,
                    };
                    let id = format!("stress-own-{key:?}");
                    let row = labelled(t, &label).child(self.field(t, key, unit, NUM_W, window, cx)).id(id);
                    col = col.child(match tip {
                        Some(tip) => row.tooltip(crate::ui::tooltip::text(tx(tip))),
                        None => row,
                    });
                }
            }
        }
        if made == Some(Made::Printed) {
            let on = s.layered();
            let toggle = widgets::toggle(t, "stress-layers", tx("stress.setup.layers"), on, true)
                .tooltip(crate::ui::tooltip::text(tx("stress.setup.layersTip")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(
                        |s| {
                            s.made = Some(Made::Printed);
                            s.layers.on = !on;
                        },
                        cx,
                    );
                }));
            let way = self
                .select(
                    t,
                    "stress-layers-way",
                    opts(Layers::WAYS.map(|a| (a, a.label()))),
                    s.layers.direction,
                    true,
                    cx,
                    |s, a| s.layers.direction = Some(a),
                )
                .w(px(KIND_W))
                .tooltip(crate::ui::tooltip::text(tx("stress.setup.layersWay")));
            col = col.child(
                div().flex().items_center().gap(px(S_2)).child(toggle.flex_1().ml(-px(S_2))).when(on, |d| d.child(way)),
            );
        }
        col
    }
}
