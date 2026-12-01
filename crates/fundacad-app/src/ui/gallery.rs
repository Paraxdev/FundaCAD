//! The kit gallery: every component in every state, forced rather than pointed at, for FUNDA_KIT shot runs.
//! FUNDA_KIT=<page> opens it as the window in place of the app, pages 1 to [`PAGES`].

use gpui::*;

use super::button::{Size, Variant};
use super::card::Kind as CardKind;
use super::chip::Tone;
use super::field::{Check, Kind as FieldKind};
use super::look::*;
use super::menu::{Menu, MenuItem};
use super::section::{divider, Divider};
use super::toggle::SwitchKind;
use super::tokens::*;
use super::*;
use crate::theme::ActiveTheme;

pub const PAGES: usize = 3;

pub struct Gallery {
    pub page: usize,
}

/// The FUNDA_KIT page, when set.
pub fn page() -> Option<usize> {
    std::env::var("FUNDA_KIT").ok()?.trim().parse().ok().filter(|p| (1..=PAGES).contains(p))
}

fn label(t: &crate::theme::Theme, s: &str) -> Div {
    div().text_size(px(FS_11)).text_color(t.text_mute).child(s.to_string())
}

/// A row of `item` in each state, under the state names.
fn states(cx: &App, name: &str, item: impl Fn(Status, usize) -> AnyElement) -> Div {
    let t = cx.theme().clone();
    div()
        .flex()
        .items_center()
        .gap(px(S_4))
        .child(label(&t, name).w(px(110.)))
        .children(Status::ALL.iter().enumerate().map(|(i, (_, s))| div().w(px(150.)).flex().child(item(*s, i))))
}

fn head(cx: &App, title: &str) -> Div {
    let t = cx.theme().clone();
    div()
        .flex()
        .gap(px(S_4))
        .mt(px(S_4))
        .child(div().w(px(110.)).text_size(px(FS_13)).font_weight(W_600).child(title.to_string()))
        .children(Status::ALL.iter().map(|(n, _)| label(&t, n).w(px(150.))))
}

fn id(page: &str, i: usize) -> ElementId {
    ElementId::NamedInteger(page.to_string().into(), i as u64)
}

fn page_1(cx: &App) -> Vec<Div> {
    let mut rows = vec![head(cx, "Buttons")];
    for (n, v) in [
        ("plain", Variant::Plain),
        ("secondary", Variant::Secondary),
        ("primary", Variant::Primary),
        ("ghost", Variant::Ghost),
        ("accent", Variant::Accent),
        ("danger", Variant::Danger),
    ] {
        rows.push(states(cx, n, |s, i| Button::new(id(n, i), "Apply").variant(v).force(s).into_any_element()));
    }
    rows.push(states(cx, "pref size", |s, i| {
        Button::new(id("pref-btn", i), "Reset").variant(Variant::Secondary).size(Size::Pref).force(s).into_any_element()
    }));
    rows.push(head(cx, "Icon buttons"));
    rows.push(states(cx, "icon-btn", |s, i| {
        IconButton::new(id("ib", i), "measure").badge(if i == 0 { "3" } else { "" }).force(s).into_any_element()
    }));
    rows.push(states(cx, "card close", |s, i| {
        IconButton::new(id("cb", i), "close").card().force(s).into_any_element()
    }));
    rows.push(head(cx, "Rail"));
    rows.push(states(cx, "rail-btn", |s, i| {
        RailButton::new(id("rail", i), "extrude", "Extrude").keys("E").force(s).labelled(false).into_any_element()
    }));
    rows.push(
        div()
            .flex()
            .gap(px(S_4))
            .ml(px(126.))
            .child(RailButton::new("rail-l", "extrude", "Extrude").sub("Push a profile").keys("E"))
            .child(RailButton::new("rail-l2", "fillet", "Fillet").keys("F").force(Status::ON)),
    );
    rows.push(head(cx, "Tabs"));
    rows.push(states(cx, "float-tab", |s, i| tabs::Tab::new(id("tab", i), "Model").force(s).into_any_element()));
    rows.push(head(cx, "Chips"));
    rows.push(
        div()
            .flex()
            .items_center()
            .gap(px(S_3))
            .ml(px(126.))
            .child(KeyChip::new("Ctrl+Shift+K"))
            .child(Chip::new("Section").icon("section"))
            .child(Chip::pill("Pill label"))
            .child(Chip::badge("NEW"))
            .child(Chip::badge("OK").tone(Tone::Ok))
            .child(Chip::badge("WARN").tone(Tone::Warn))
            .child(Chip::badge("ERROR").tone(Tone::Error))
            .child(Chip::badge("ACCENT").tone(Tone::Accent)),
    );
    rows
}

fn page_2(cx: &App) -> Vec<Div> {
    let mut rows = vec![head(cx, "Choices")];
    rows.push(states(cx, "opt-row", |s, i| {
        OptRow::new(id("opt", i), "Millimetres").hint("mm").force(s).into_any_element()
    }));
    rows.push(states(cx, "toggle", |s, i| Toggle::new(id("tg", i), "Grid", false).force(s).into_any_element()));
    rows.push(states(cx, "ft-switch", |s, i| Switch::new(id("sw", i), false).force(s).into_any_element()));
    rows.push(states(cx, "param-switch", |s, i| {
        Switch::new(id("ps", i), false).kind(SwitchKind::Param).force(s).into_any_element()
    }));
    rows.push(states(cx, "checkbox", |s, i| {
        Checkbox::new(id("ck", i), false).label("Invert").force(s).into_any_element()
    }));
    rows.push(states(cx, "slider", |s, i| Slider::new(id("sl", i), 0.4).force(s).into_any_element()));
    rows.push(states(cx, "segmented", |s, i| {
        Segmented::new(id("seg", i), "a").option("a", "S").option("b", "M").force_last(s).into_any_element()
    }));
    rows.push(head(cx, "Fields"));
    let opts = || vec![Choice::new("mm", "Millimetres"), Choice::new("in", "Inches")];
    rows.push(states(cx, "select", |s, i| Select::new(id("sel", i), opts(), "mm").force(s).into_any_element()));
    rows.push(states(cx, "select pref", |s, i| {
        Select::new(id("selp", i), opts(), "mm").pref().force(s).into_any_element()
    }));
    rows.push(states(cx, "text", |s, i| Field::new(id("tx", i)).value("Bracket").force(s).into_any_element()));
    rows.push(states(cx, "number+unit", |s, i| {
        Field::number(id("nm", i)).value("12.5").unit("mm", false).force(s).into_any_element()
    }));
    rows.push(states(cx, "pref number", |s, i| {
        Field::new(id("pn", i)).kind(FieldKind::Pref).value("60").force(s).into_any_element()
    }));
    rows.push(
        div()
            .flex()
            .gap(px(S_4))
            .ml(px(126.))
            .child(div().w(px(150.)).child(Field::number("err").value("2*x").check(Check::Error)))
            .child(div().w(px(150.)).child(Field::number("stale").value("4").check(Check::Stale).unit("mm", true)))
            .child(div().w(px(150.)).child(Field::new("ph").placeholder("Search"))),
    );
    rows
}

fn page_3(cx: &App) -> Vec<Div> {
    let t = cx.theme().clone();
    let menu = Menu::new("menu")
        .child(MenuItem::new("m1", "Edit sketch").icon("sketch").keys("Enter"))
        .child(MenuItem::new("m2", "Rename").keys("F2").force(Status::HOVER))
        .child(MenuItem::new("m3", "Export").submenu())
        .child(MenuItem::new("m4", "Suppress").disabled(true))
        .child(divider(&t, Divider::Menu))
        .child(MenuItem::new("m5", "Delete").danger().keys("Del"))
        .child(MenuItem::new("m6", "Delete all").danger().force(Status::HOVER));
    let pop = Popover::new("pop")
        .child(SectionHeader::pop("Display"))
        .child(ChoiceList::new(
            "pop-list",
            vec![
                Choice::new("a", "Shaded"),
                Choice::new("b", "Wireframe").hint("edges only"),
                Choice::new("c", "Hidden").disabled(true),
            ],
            "a",
        ))
        .child(divider(&t, Divider::Rule))
        .child(Button::new("pop-wide", "Add view").variant(Variant::Accent).full_width().icon("plus"));
    let card = |k: CardKind, name: &'static str| {
        div().w(px(260.)).child(
            Card::new(name)
                .kind(k)
                .title(name)
                .action(IconButton::new((name, 1usize), "more").card())
                .action(IconButton::new((name, 2usize), "close").card())
                .child(InspectorRow::new("Distance").child(Field::number((name, 3usize)).value("10").unit("mm", false)))
                .child(
                    InspectorRow::new("Taper")
                        .fx(true)
                        .child(Field::number((name, 4usize)).value("2*a").unit("°", true)),
                )
                .child(InspectorRow::new("Flip").child(Switch::new((name, 5usize), true).kind(SwitchKind::Param)))
                .foot(Button::new((name, 6usize), "OK").primary()),
        )
    };
    let prefs = |s: Status, n: &'static str| {
        PrefsCard::new(n, "Units")
            .hint("Length unit for new documents.")
            .control(Select::new((n, 1usize), vec![Choice::new("mm", "Millimetres")], "mm").pref())
            .force(s)
    };
    vec![
        div()
            .flex()
            .gap(px(S_4))
            .items_start()
            .child(card(CardKind::Float, "Float"))
            .child(card(CardKind::Solid, "Solid"))
            .child(card(CardKind::Glass, "Glass"))
            .child(pop),
        div()
            .flex()
            .gap(px(S_4))
            .items_start()
            .child(menu)
            .child(
                div()
                    .w(px(240.))
                    .flex()
                    .flex_col()
                    .gap(px(S_0))
                    .child(SectionHeader::new("Recent").first())
                    .child(ListRow::new("lr1", "bracket.fcad").icon("file").trailing("2 min"))
                    .child(ListRow::new("lr2", "hinge.fcad").icon("file").force(Status::HOVER))
                    .child(ListRow::new("lr3", "plate.fcad").icon("file").selected(true))
                    .child(ListRow::new("lr4", "old.fcad").icon("file").disabled(true))
                    .child(SectionHeader::new("Hint"))
                    .child(tooltip::Tip("Measure (M)".into())),
            )
            .child(
                div()
                    .w(px(300.))
                    .flex()
                    .flex_col()
                    .gap(px(S_3))
                    .child(prefs(Status::REST, "pc1"))
                    .child(prefs(Status::HOVER, "pc2")),
            ),
    ]
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let rows = match self.page {
            2 => page_2(cx),
            3 => page_3(cx),
            _ => page_1(cx),
        };
        div()
            .size_full()
            .bg(t.bg)
            .text_color(t.text)
            .font_family(UI_FONT)
            .text_size(px(FS_13))
            .p(px(S_5))
            .flex()
            .flex_col()
            .gap(px(S_3))
            .children(rows)
            .child(super::frost_drop())
    }
}
