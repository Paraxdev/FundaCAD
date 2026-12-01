//! Preferences, Plugins: every plugin found, what it adds and a switch for each, as FundaCAD 1's PluginsSection. The
//! `plugins` command opens Preferences on that page.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use crate::commands::Group;
use crate::i18n::{self, tr, Label};
use crate::motion::{self, mix, Transition};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, S_2, S_3, W_SEMIBOLD};
use crate::ui::text;

pub fn install(window: &mut Window, cx: &mut App) {
    crate::commands::register(cx, "plugins", Label::Key("plugins.command"), Group::Tools, |w, cx| {
        crate::prefs::open_at(crate::prefs::Page::Plugins, w, cx)
    });
    // FUNDA_PANEL=plugins opens it at start, for captures.
    if std::env::var("FUNDA_PANEL").is_ok_and(|p| p == "plugins") {
        window.defer(cx, |w, cx| crate::prefs::open_at(crate::prefs::Page::Plugins, w, cx));
    }
}

/// A pill switch, on to the right.
pub fn switch(t: &Theme, id: impl Into<ElementId>, on: bool) -> Transition<Stateful<Div>> {
    let (track_off, track_on, knob_off, knob_on) = (t.raised_2, t.accent, t.text_dim, t.on_accent);
    let id = id.into();
    let el = div().id(id.clone()).w(px(30.)).h(px(16.)).flex_none().flex().items_center().px(px(2.)).rounded(px(8.));
    // `.ui-switch-knob`: a 14px slide on --t-fast, the track and knob colours with it.
    motion::toggle(id, on, el, move |d, m| {
        d.bg(mix(track_off, track_on, m.on))
            .child(div().size(px(12.)).rounded(px(6.)).left(px(14. * m.on)).bg(mix(knob_off, knob_on, m.on)))
    })
}

fn row(t: &Theme, f: &super::Found, last: bool, cx: &mut App) -> AnyElement {
    let m = &f.manifest;
    let on = super::enabled(cx, &m.id);
    let settings = match on.then(|| super::settings_of(&m.id)).flatten() {
        Some(draw) => Some(draw(t, cx)),
        None => super::settings(cx, &m.id, t),
    };
    let id = m.id.clone();
    let origin = if f.native { i18n::t("plugins.origin.bundled") } else { i18n::t("plugins.origin.installed") };
    let mut info = vec![format!("{origin} \u{b7} {} \u{b7} v{}", m.kind, m.version)];
    if !m.grants.is_empty() {
        info.push(tr!("plugins.mayUse", grants = m.grants.join(", ")));
    }
    info.extend(f.engine_part());
    let head = div()
        .flex()
        .gap(px(S_3))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(m.name.clone()))
                .child(text(t, FS_MICRO).text_color(t.text_dim).child(m.summary.clone()))
                .children(info.into_iter().map(|l| text(t, FS_MICRO).text_color(t.text_mute).child(l)))
                .children(f.problem.clone().map(|p| text(t, FS_MICRO).text_color(t.warn).child(p))),
        )
        .child(
            switch(t, SharedString::from(format!("plugin-{}", m.id)), on)
                .on_click(move |_, _, cx| super::set_enabled(cx, &id, !on)),
        );
    div()
        .flex()
        .flex_col()
        .gap(px(S_3))
        .py(px(S_2))
        .when(!last, |d| d.border_b_1().border_color(t.line))
        .child(head)
        .children(settings)
        .into_any_element()
}

/// The list of plugins, or the line saying there are none.
pub fn list(t: &Theme, cx: &mut App) -> AnyElement {
    let found = super::found(cx);
    if found.is_empty() {
        return text(t, FS_SMALL).text_color(t.text_dim).child(i18n::t("plugins.none")).into_any_element();
    }
    let n = found.len();
    div()
        .flex()
        .flex_col()
        .children(found.iter().enumerate().map(|(i, f)| row(t, f, i + 1 == n, cx)).collect::<Vec<_>>())
        .into_any_element()
}
