//! The command palette on Ctrl+K, FundaCAD 1's overlays/CommandPalette.vue.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::{score, Overlay};
use crate::commands;
use crate::motion::{self, Paint};
use crate::plugins::offers;
use crate::theme::{inner_radius, Rgb, Theme, FLOAT_RADIUS, FS_BODY, FS_SMALL, S_1, S_2, S_3, S_4, S_5};
use crate::ui::tokens::{BORDER, Z_MODAL};
use crate::ui::{compact, text};

actions!(palette, [Up, Down, Pick, Close]);

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;

const CONTEXT: &str = "Palette";
const SHOWN: usize = 40;
/// `.cmdk-backdrop`, the same in every theme.
pub const SCRIM: Rgb = Rgb::rgba(0, 0, 0, 0.45);

/// After gpui_kit::init, so these beat the text field's own up, down and escape.
pub fn bind(cx: &mut App) {
    let ctx = Some("Palette > Input");
    cx.bind_keys([
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("enter", Pick, ctx),
        KeyBinding::new("escape", Close, ctx),
    ]);
}

pub struct Palette {
    input: Entity<InputState>,
    active: usize,
    scroll: ScrollHandle,
    _events: Subscription,
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Overlay>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("palette.placeholder")));
        input.update(cx, |s, cx| s.focus(window, cx));
        let events = cx.subscribe_in(&input, window, |this, _, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                if let Some(p) = &mut this.palette {
                    p.active = 0;
                    p.scroll.scroll_to_item(0);
                }
                cx.notify();
            }
        });
        Self { input, active: 0, scroll: ScrollHandle::new(), _events: events }
    }
}

/// A row of the palette: the command, its group and its key.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: &'static str,
    pub label: SharedString,
    /// Also searched, so a tool's English name finds it in any language.
    pub english: SharedString,
    pub group: SharedString,
}

/// The best `SHOWN` of `rows` for `query`, best first, the order given kept between equals.
pub fn rank(rows: Vec<Hit>, query: &str) -> Vec<Hit> {
    let query = query.to_lowercase();
    let of = |name: &str| score::score(&query, &name.to_lowercase());
    let mut scored: Vec<(f32, Hit)> =
        rows.into_iter().map(|h| (of(&h.label).max(of(&h.english)), h)).filter(|(s, _)| *s > 0.).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(SHOWN).map(|(_, h)| h).collect()
}

/// FundaCAD 1 lists the ribbon's tools before the menus' commands, so an empty query opens on Sketch and Extrude.
pub fn leads(group: commands::Group) -> bool {
    matches!(group, commands::Group::Tools | commands::Group::Sketch)
}

/// A row at rest, under the pointer and active, `.opt-row` and `.cmdk-item.is-active`.
pub fn row_paints(t: &Theme) -> [Paint; 3] {
    let clear = Rgb::TRANSPARENT;
    [
        Paint::new(clear, t.text, clear),
        Paint::new(t.hover_wash, t.text, clear),
        Paint::new(t.accent_wash, t.accent_hot, clear),
    ]
}

impl Overlay {
    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            self.release_keyboard(window, cx);
            cx.notify();
        }
    }

    fn hits(&self, cx: &App) -> Vec<Hit> {
        let Some(p) = &self.palette else { return Vec::new() };
        let query = p.input.read(cx).value();
        let mut cmds = commands::available(cx);
        let offered = if query.trim().is_empty() { offers::for_selection(cx, &cmds) } else { Vec::new() };
        cmds.sort_by_key(|c| (!leads(c.group), !offered.contains(&c.id)));
        let rows = cmds
            .into_iter()
            .map(|c| Hit { id: c.id, english: c.english(), label: c.label, group: c.group.label() })
            .collect();
        rank(rows, query.trim())
    }

    fn run_hit(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        window.defer(cx, move |window, cx| commands::run(id, window, cx));
    }

    fn move_active(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.hits(cx).len() as isize;
        if let (Some(p), true) = (&mut self.palette, n > 0) {
            p.active = (p.active as isize + by).rem_euclid(n) as usize;
            p.scroll.scroll_to_item(p.active);
            cx.notify();
        }
    }

    pub(super) fn render_palette(&self, t: &Theme, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let hits = self.hits(cx);
        let active = p.active.min(hits.len().saturating_sub(1));
        let mut list = div()
            .id("palette-list")
            .debug_selector(|| "palette-list".into())
            .flex()
            .flex_col()
            .map(|d| if compact::on() { d.min_h_0() } else { d.max_h(px(360.)) })
            .overflow_y_scroll()
            .track_scroll(&p.scroll)
            .p(px(S_1));
        if hits.is_empty() {
            list =
                list.child(text(t, FS_SMALL).text_color(t.text_mute).p(px(S_3)).child(crate::i18n::t("palette.empty")));
        }
        let [rest, hover, lit] = row_paints(t);
        for (i, hit) in hits.into_iter().enumerate() {
            let id = hit.id;
            let row = text(t, FS_BODY)
                .id(("hit", i))
                .debug_selector(move || format!("hit-{i}"))
                .flex()
                .items_center()
                .gap(px(S_3))
                .px(px(S_4))
                .py(px(S_3))
                .rounded(px(inner_radius(FLOAT_RADIUS, S_1 + BORDER)))
                .squircle()
                .cursor_pointer()
                .child(div().flex_1().child(hit.label))
                .child(text(t, 11.).text_color(t.text_mute).child(hit.group.to_uppercase()))
                .when_some(commands::hint(cx, id), |d, k| d.child(text(t, 11.).text_color(t.text_mute).child(k)));
            list = list.child(
                motion::tinted(("hit-bg", i), row, i == active, rest, hover, lit)
                    .on_click(cx.listener(move |this, _, window, cx| this.run_hit(id, window, cx))),
            );
        }
        let card =
            div()
                .id("palette")
                .key_context(CONTEXT)
                .occlude()
                .w(px(560.))
                .map(|d| if compact::on() { d.max_w_full().max_h_full() } else { d.mt(px(96.)) })
                .flex()
                .flex_col()
                .rounded(px(FLOAT_RADIUS))
                .squircle()
                .bg(t.panel_2)
                .border_1()
                .border_color(t.line_strong)
                .shadow(t.float_shadow.clone())
                .on_action(cx.listener(|this, _: &Up, _, cx| this.move_active(-1, cx)))
                .on_action(cx.listener(|this, _: &Down, _, cx| this.move_active(1, cx)))
                .on_action(cx.listener(|this, _: &Close, window, cx| this.close_palette(window, cx)))
                .on_action(cx.listener(|this, _: &Pick, window, cx| {
                    let hits = this.hits(cx);
                    let at = this.palette.as_ref().map_or(0, |p| p.active);
                    if let Some(hit) = hits.get(at.min(hits.len().saturating_sub(1))) {
                        this.run_hit(hit.id, window, cx);
                    }
                }))
                .child(div().p(px(if compact::on() { S_3 } else { S_5 })).border_b_1().border_color(t.line).child(
                    Input::new(&p.input).appearance(false).bordered(false).focus_bordered(false).text_size(px(15.)),
                ))
                .child(list);
        let scrim = compact::scrim(div(), S_2)
            .id("palette-scrim")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_palette(window, cx)))
            .child(motion::pop_in(
                "palette-in",
                card.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            ));
        // GPUI has no backdrop-filter, so FC1's 2px blur under the scrim is left out.
        Some(deferred(motion::scrim_in("palette-scrim-in", scrim, SCRIM)).with_priority(Z_MODAL).into_any_element())
    }
}
