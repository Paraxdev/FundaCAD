//! The Inspect family's cards, FundaCAD 1's overlays/*Panel.vue in the tool card's style: Measure, Section View,
//! Properties, Overhang, Draft analysis, Interference, Printability, Bed Fit and Explode, plus the chips of what stays on.

mod cards;
mod edge_len;
mod remembered;
mod section;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::tool_card::settle_ambient;
use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{self, tr, Label};
use crate::inspect::filament::Prefs as Filament;
use crate::inspect::printcheck::Settings;
use crate::inspect::{bedfit, isolate, Row};
use crate::motion::{glass_in, hover_wash, layer, pop_in, Transition, Wash};
use crate::overlay::{self, Toast};
use crate::theme::{Rgb, Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_SMALL, R_LG, R_MD, R_PILL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{chip, compact, text};
use crate::viewport::inspecting::Card;
use crate::viewport::Viewport;

/// What the cards remember between openings. The print estimate and the bed are kept in the settings too.
pub(super) struct Prefs {
    pub filament: Filament,
    pub bed: &'static str,
    pub custom_bed: [f64; 3],
    pub check: Settings,
    pub clearance: Option<f64>,
}

impl Global for Prefs {}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            filament: Filament::default(),
            bed: bedfit::DEFAULT,
            custom_bed: [220.0, 220.0, 250.0],
            check: Settings::default(),
            clearance: None,
        }
    }
}

fn toast(cx: &mut App, words: &str) {
    overlay::toast(cx, Toast::info(words.to_string()));
}

pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    cx.set_global(remembered::read());
    let cards = [
        ("measure", "tool.measure", Card::Measure),
        ("properties", "tool.properties", Card::Properties),
        ("draft-analysis", "tool.overhang", Card::Overhang),
        ("draft-check", "tool.draftCheck", Card::Draft),
        ("interference", "tool.interference", Card::Interference),
        ("printability", "inspect.printability", Card::Printability),
        ("bed-fit", "inspect.bedFit", Card::BedFit),
    ];
    for (id, label, card) in cards {
        let v = viewport.clone();
        register(cx, id, Label::Key(label), Group::Tools, move |_, cx| open(&v, card, cx));
    }
    let v = viewport.clone();
    register(cx, "section", Label::Key("rail.sectionView"), Group::Tools, move |window, cx| {
        section::run(&v, window, cx);
    });
    let v = viewport.clone();
    register(cx, "explode", Label::Key("tool.explode"), Group::Tools, move |_, cx| explode(&v, cx));
    section::install_keys(viewport, cx);
    edge_len::install_keys(viewport, cx);
    let v = viewport.clone();
    register(cx, "isolate", Label::Key("rail.isolate"), Group::Tools, move |_, cx| {
        let view = v.read(cx);
        if view.isolated().is_some() {
            return v.update(cx, |v, cx| v.set_isolate(None, cx));
        }
        let keep = isolate::unique(view.selection().picks.iter().filter_map(|p| p.body().map(str::to_string)));
        if keep.is_empty() {
            return toast(cx, &i18n::t("rail.isolateHint"));
        }
        v.update(cx, |v, cx| v.set_isolate(Some(keep), cx));
    });
}

fn open(viewport: &Entity<Viewport>, card: Card, cx: &mut App) {
    if viewport.read(cx).doc().is_none() {
        return toast(cx, &i18n::t("tool.openDocumentFirst"));
    }
    if card == Card::Interference && viewport.read(cx).body_count() < 2 {
        return toast(cx, &i18n::t("interference.status.oneBody"));
    }
    viewport.update(cx, |v, cx| {
        let again = v.inspecting().card == Some(card);
        v.open_card(if again { None } else { Some(card) }, cx);
    });
    if card == Card::Interference && viewport.read(cx).inspecting().card == Some(card) {
        cards::check_interference(viewport, cx);
    }
}

/// Spreads the parts and opens the card, or puts them back when they are apart.
fn explode(viewport: &Entity<Viewport>, cx: &mut App) {
    let v = viewport.read(cx);
    if v.exploded().is_some() {
        return viewport.update(cx, |v, cx| v.set_explode(None, cx));
    }
    if !v.explodable() {
        return toast(cx, &i18n::t("inspect.explode.needTwo"));
    }
    if v.section_blocked() {
        return toast(cx, &i18n::t("shell.section.blockedTip"));
    }
    settle_ambient(viewport, None, cx);
    if viewport.read(cx).running().is_some() {
        return;
    }
    viewport.update(cx, |v, cx| {
        v.explode(cx);
        v.open_card(Some(Card::Explode), cx);
    });
}

/// `fill`, with the hover wash laid over it under the pointer.
fn washed(d: Stateful<Div>, t: &Theme, id: &str, fill: Rgb) -> Transition<Stateful<Div>> {
    hover_wash(SharedString::from(format!("{id}-wash")), d.bg(fill), Wash::bg(layer(t.hover_wash, fill)))
}

pub(super) fn button(
    t: &Theme,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Transition<Stateful<Div>> {
    face(t, id.into(), None, label.into(), primary, false)
}

/// A `button` that acts, its icon beside the words.
pub(super) fn action(
    t: &Theme,
    id: impl Into<SharedString>,
    glyph: &str,
    label: impl Into<SharedString>,
    primary: bool,
) -> Transition<Stateful<Div>> {
    face(t, id.into(), Some(glyph), label.into(), primary, false)
}

/// An `action` whose words take a second line where the card is narrower than they are.
pub(super) fn wrapping_action(
    t: &Theme,
    id: impl Into<SharedString>,
    glyph: &str,
    label: impl Into<SharedString>,
) -> Transition<Stateful<Div>> {
    face(t, id.into(), Some(glyph), label.into(), false, true)
}

fn face(
    t: &Theme,
    id: SharedString,
    glyph: Option<&str>,
    label: SharedString,
    primary: bool,
    wraps: bool,
) -> Transition<Stateful<Div>> {
    let (selector, wash) = (id.clone(), id.clone());
    text(t, FS_SMALL)
        .id(ElementId::Name(id))
        .debug_selector(move || selector.to_string())
        .map(|d| match wraps {
            true => d.max_w_full().min_h(px(compact::press(26.))).py(px(S_1)),
            false => d.h(px(compact::press(26.))).whitespace_nowrap(),
        })
        .px(px(S_3))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(S_1))
        .rounded(px(R_LG))
        .squircle()
        .font_weight(W_SEMIBOLD)
        .cursor_pointer()
        .map(|d| match primary {
            true => d.text_color(t.on_accent),
            false => d.border_1().border_color(t.control_edge).text_color(t.text),
        })
        .children(glyph.map(|g| crate::ui::icon(g, 14., if primary { t.on_accent } else { t.text })))
        .map(|d| washed(d, t, &wash, if primary { t.accent } else { t.field_bg }))
        // Text on its own never shrinks below one line, so it needs a box that may.
        .map(|d| match wraps {
            true => d.child(div().min_w_0().text_center().child(label)),
            false => d.child(label),
        })
}

/// One of a set of choices, lit when it is the one in use.
pub(super) fn choice(
    t: &Theme,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    on: bool,
) -> Transition<Stateful<Div>> {
    let id: SharedString = id.into();
    let (selector, wash) = (id.clone(), id.clone());
    text(t, FS_SMALL)
        .id(ElementId::Name(id))
        .debug_selector(move || selector.to_string())
        .h(px(compact::press(24.)))
        .px(px(S_2))
        .flex()
        .items_center()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .border_1()
        .cursor_pointer()
        .map(|d| match on {
            true => d.border_color(t.accent).text_color(t.text),
            false => d.border_color(t.control_edge).text_color(t.text_dim),
        })
        .map(|d| washed(d, t, &wash, if on { t.accent_wash } else { t.field_bg }))
        .child(label.into())
}

pub(super) fn line(t: &Theme, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .justify_between()
        .gap(px(S_2))
        .child(text(t, FS_SMALL).text_color(t.text_mute).child(name.into()))
        .child(text(t, FS_SMALL).min_w_0().text_right().child(value.into()))
}

pub(super) fn rows(t: &Theme, rows: &[Row]) -> Div {
    div().flex().flex_col().gap(px(S_1)).children(rows.iter().map(|(k, v)| match k.is_empty() {
        true => text(t, FS_SMALL).text_color(t.text_mute).child(v.clone()),
        false => line(t, k.clone(), v.clone()),
    }))
}

pub(super) fn swatch(rgb: u32) -> Div {
    div().flex_none().size(px(10.)).rounded(px(R_PILL)).bg(Rgb::hex(rgb))
}

pub(super) fn striped_swatch(rgb: u32) -> Div {
    swatch(rgb).overflow_hidden().child(div().size_full().bg(pattern_slash(gpui::black().opacity(0.6), 1.5, 2.5)))
}

/// A number with a minus and a plus, `on` gets -1 or 1.
pub(super) fn stepper(
    t: &Theme,
    id: &str,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    on: impl Fn(f64, &mut App) + Clone + 'static,
) -> Div {
    let (down, up) = (on.clone(), on);
    let small = |label: &'static str, key: String| {
        let (selector, wash) = (key.clone(), key.clone());
        text(t, FS_SMALL)
            .id(ElementId::Name(key.into()))
            .debug_selector(move || selector)
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_MD))
            .squircle()
            .border_1()
            .border_color(t.control_edge)
            .cursor_pointer()
            .map(|d| washed(d, t, &wash, t.field_bg))
            .child(label)
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(S_2))
        .child(text(t, FS_SMALL).text_color(t.text_mute).child(name.into()))
        .child(
            div()
                .ml_auto()
                .flex()
                .items_center()
                .gap(px(S_1))
                .child(small("-", format!("{id}:down")).on_click(move |_, _, cx| down(-1.0, cx)))
                .child(text(t, FS_SMALL).min_w(px(64.)).text_center().child(value.into()))
                .child(small("+", format!("{id}:up")).on_click(move |_, _, cx| up(1.0, cx))),
        )
}

pub(super) fn frame(t: &Theme, title: &str, id: &'static str, cx: &mut Context<Shell>) -> Stateful<Div> {
    let close = button(t, "inspect:close", i18n::t("common.close"), false).ml_auto();
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(S_2))
        .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(title.to_string()))
        .child(close.on_click(cx.listener(|this, _, _, cx| {
            this.viewport.update(cx, |v, cx| v.open_card(None, cx));
        })));
    chip(t)
        .id(id)
        .debug_selector(move || id.into())
        .w_full()
        .p(px(S_3))
        .flex()
        .flex_col()
        .gap(px(S_2))
        .occlude()
        .child(head)
}

#[derive(Debug, PartialEq)]
enum FootAct {
    SectionOff,
    Run(&'static str),
}

/// FundaCAD 1's rail toggles: Section View switches off when on, Isolate's own command turns it off, Measure opens its
/// card.
fn foot_act(label: &str, foot: super::rail::Foot) -> Option<FootAct> {
    match label {
        "Section View" if foot.section => Some(FootAct::SectionOff),
        "Section View" => Some(FootAct::Run("section")),
        "Isolate" => Some(FootAct::Run("isolate")),
        "Measure" => Some(FootAct::Run("measure")),
        _ => None,
    }
}

impl Shell {
    /// The open Inspect card, or the chips of a Section or Isolate left on.
    pub(super) fn rail_foot(&self, cx: &App) -> super::rail::Foot {
        let v = self.viewport.read(cx);
        super::rail::Foot { isolate: v.isolated().is_some(), section: v.inspecting().section.is_some() }
    }

    pub(super) fn rail_tool(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        match foot_act(label, self.rail_foot(cx)) {
            Some(FootAct::SectionOff) => self.viewport.update(cx, |v, cx| v.stop_section(cx)),
            Some(FootAct::Run(command)) => crate::commands::run(command, window, cx),
            None => {}
        }
    }

    pub(super) fn inspect_card(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = self.viewport.read(cx);
        let i = v.inspecting();
        match i.card {
            Some(card) => {
                // Another card says nothing of the parts being apart, so their chip stays under it.
                let apart = (card != Card::Explode).then(|| self.explode_bar(t, cx)).flatten();
                let apart = apart.map(|bar| chip(t).id("explode-chip").w_full().p(px(S_2)).occlude().child(bar));
                let card = glass_in(SharedString::from(format!("inspect-card-in:{card:?}")), self.card(t, card, cx));
                Some(div().flex().flex_col().gap(px(S_2)).child(card).children(apart).into_any_element())
            }
            None if shown(v) => Some(pop_in("view-chips-in", self.view_chips(t, cx)).into_any_element()),
            None => None,
        }
    }

    /// Says that the parts are drawn away from their places, None while they are together.
    fn explode_bar(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        self.viewport.read(cx).exploded()?;
        let edit = action(t, "explode:edit", "pen", i18n::t("shell.section.edit"), false).on_click(
            cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.open_card(Some(Card::Explode), cx))),
        );
        let buttons = div().flex().flex_wrap().justify_end().gap(px(S_1)).child(edit).child(self.explode_off(t, cx));
        Some(bar(t, i18n::t("inspect.explode.on")).child(buttons))
    }

    fn explode_off(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        action(t, "explode:off", "close", i18n::t("shell.section.off"), false)
            .tooltip(crate::ui::tooltip::text(i18n::t("inspect.explode.offTip")))
            .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.set_explode(None, cx))))
    }

    fn view_chips(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let v = self.viewport.read(cx);
        let (section, isolate) = (v.inspecting().section, v.isolated());
        let bar = |label: String| bar(t, label);
        chip(t)
            .id("inspect-chips")
            .w_full()
            .p(px(S_2))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .when_some(section, |d, cut| {
                d.child(bar(i18n::t("shell.section.on")).child(self.section_off(t, cx)))
                    .child(self.section_buttons(&cut, t, cx))
            })
            .children(self.explode_bar(t, cx))
            .when_some(isolate, |d, n| {
                let label = tr!("inspect.isolated", n = n);
                d.child(bar(label).child(
                    action(t, "isolate:off", "close", i18n::t("shell.section.off"), false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.viewport.update(cx, |v, cx| v.set_isolate(None, cx));
                        },
                    )),
                ))
            })
    }
}

fn bar(t: &Theme, label: String) -> Div {
    div().flex().items_center().justify_between().gap(px(S_2)).child(text(t, FS_SMALL).child(label))
}

/// Whether the right column holds an inspect card or the view chips beside History, `place::card_w` wide.
pub(in crate::shell) fn shown(v: &Viewport) -> bool {
    let i = v.inspecting();
    i.card.is_some() || i.section.is_some() || v.exploded().is_some() || v.isolated().is_some()
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod cards_tests;
#[cfg(test)]
#[path = "clash_check_tests.rs"]
mod clash_check_tests;
#[cfg(test)]
#[path = "explode_tests.rs"]
mod explode_tests;
#[cfg(test)]
#[path = "toggle_commands_tests.rs"]
mod tests;
