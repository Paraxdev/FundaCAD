use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::regions::{self, Region};
use super::Shell;
use crate::diag::update::Channel;
use crate::theme::{Mode, Theme, FLOAT_CHIP_RADIUS, FS_MICRO, FS_SMALL, S_1, S_3, S_4, W_BOLD, W_MEDIUM};
use crate::ui::{icon_button, text};

/// Viewbox 640 by 124 shown 22 high. The SVG carries that natural size, as GPUI rasterises at 2x and the GPU minifies without mipmaps.
const LOCKUP_W: f32 = 640. * 22. / 124.;
pub(super) const HEIGHT: f32 = 36.;

#[cfg(test)]
#[path = "titlebar_tests.rs"]
mod tests;

impl Shell {
    pub(super) fn titlebar(&self, t: &Theme, ring: Div, cx: &App) -> Div {
        let doc = &self.doc;
        let home_ink = if crate::home::is_shown(cx) { t.accent_hot } else { t.text_dim };
        let (can_undo, can_redo) = (crate::commands::enabled(cx, "undo"), crate::commands::enabled(cx, "redo"));

        div()
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(S_4))
            .px(px(S_4))
            .bg(t.panel)
            .border_b_1()
            .border_color(t.line)
            .child(
                // The wordmark ink is fixed in the SVG, so the light themes get the dark ink asset.
                img(match t.mode {
                    Mode::Dark => "brand/fundacad-lockup-app.svg",
                    Mode::Light => "brand/fundacad-lockup-app-light.svg",
                })
                .h(px(22.))
                .w(px(LOCKUP_W))
                .flex_none(),
            )
            .children(wip_chip(crate::diag::updater::VERSION))
            .child(
                icon_button(t, "home", "home", 24., 15., home_ink)
                    .on_click(|_, window, cx| crate::commands::run("home", window, cx)),
            )
            .child(
                crate::overlay::menubar(t, cx)
                    .key_context(regions::context(Region::Menubar))
                    .on_key_down(|e, window, cx| {
                        let k = &e.keystroke;
                        if !k.modifiers.modified() && ["enter", "space", "down"].contains(&k.key.as_str()) {
                            cx.stop_propagation();
                            crate::overlay::open_bar(window, cx, 0);
                        }
                    })
                    .child(ring),
            )
            .child(
                icon_button(t, "undo", "undo", 24., 15., t.text_dim)
                    .when(!can_undo, |d| d.opacity(0.5))
                    .on_click(|_, window, cx| crate::commands::run("undo", window, cx)),
            )
            .child(
                icon_button(t, "redo", "redo", 24., 15., t.text_dim)
                    .when(!can_redo, |d| d.opacity(0.5))
                    .on_click(|_, window, cx| crate::commands::run("redo", window, cx)),
            )
            .child(context_chip(t, crate::commands::mode(cx) == crate::commands::Mode::Sketch))
            .child(
                text(t, FS_SMALL)
                    .id("doc-name")
                    .min_w_0()
                    .flex()
                    .on_mouse_down(MouseButton::Right, |e, window, cx| {
                        crate::overlay::open_menu(window, cx, e.position, doc_menu(cx));
                    })
                    .font_weight(W_MEDIUM)
                    .text_color(if doc.dirty { t.text } else { t.text_mute })
                    .child(div().min_w_0().truncate().child(doc.name.clone()))
                    .when(doc.dirty, |d| d.child(div().flex_none().text_color(t.accent).child("*"))),
            )
            .children(crate::files::open_notice::chip(cx))
            .children(assistant_chip(cx))
            .child(crate::overlay::notice_slot(t, cx))
            .children(self.workspace_segments(t, cx))
    }
}

/// The red chip's words for a build of `version`, none for a finished one.
fn wip_label(version: &str) -> Option<String> {
    let key = match Channel::of_version(version) {
        Channel::Stable => return None,
        Channel::Rc => Channel::Rc.label_key(),
        Channel::Develop => "shell.wip.label",
    };
    Some(crate::i18n::t(key))
}

fn wip_chip(version: &str) -> Option<Stateful<Div>> {
    let chip = crate::ui::chip::Chip::badge(wip_label(version)?).tone(crate::ui::chip::Tone::Error);
    let el = div().id("wip-chip").flex_none().child(chip);
    #[cfg(test)]
    let el = el.debug_selector(|| "wip-chip".into());
    Some(el.tooltip(crate::ui::tooltip::text(crate::i18n::t("shell.wip.tip"))))
}

/// Who is connected to the shared document. Clicking it opens the AI assistants preferences.
fn assistant_chip(cx: &App) -> Option<Stateful<Div>> {
    let guests = crate::live::guests(cx);
    if guests.is_empty() {
        return None;
    }
    let name = guests.join(", ");
    let mode = crate::live::mode().id();
    let tip = match guests.len() {
        1 => crate::i18n::tr!("prefs.mcp.statusOne", name = name.as_str(), mode = mode),
        n => crate::i18n::tr!("prefs.mcp.statusMany", n = n as i64, mode = mode),
    };
    let chip = crate::ui::chip::Chip::badge(crate::i18n::tr!("prefs.mcp.badge", name = name.as_str()))
        .tone(crate::ui::chip::Tone::Accent);
    Some(
        div()
            .id("assistant-chip")
            .flex_none()
            .cursor_pointer()
            .child(chip)
            .on_click(|_, window, cx| crate::prefs::open_at(crate::prefs::Page::Mcp, window, cx))
            .tooltip(crate::ui::tooltip::text(tip)),
    )
}

/// FundaCAD 1's context tab, "SKETCH" in the accent while a sketch is open and "SOLID" otherwise.
fn context_chip(t: &Theme, sketching: bool) -> Stateful<Div> {
    let chip = text(t, FS_MICRO)
        .id("context-tab")
        .font_weight(W_BOLD)
        // GPUI has no letter-spacing, the CSS .8px across five letters goes into the padding.
        .px(px(S_3 + 2.))
        .py(px(S_1))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .border_1();
    if sketching {
        chip.bg(t.accent_tint)
            .border_color(t.accent)
            .text_color(t.accent_hot)
            .shadow(vec![BoxShadow {
                color: t.accent_tint_2.into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            }])
            .child(crate::i18n::t("shell.context.sketch"))
    } else {
        chip.bg(t.panel_2).border_color(t.line).text_color(t.text_dim).child(crate::i18n::t("shell.context.solid"))
    }
}

/// The document name's right click menu.
fn doc_menu(cx: &App) -> Vec<crate::overlay::MenuRow> {
    use crate::overlay::{MenuItem, MenuRow};
    let mut rows = vec![MenuRow::Item(MenuItem::command(cx, "save")), MenuRow::Item(MenuItem::command(cx, "save-as"))];
    let path = crate::files::current(cx).and_then(|f| f.read(cx).path().map(std::path::Path::to_path_buf));
    rows.push(MenuRow::Separator);
    let missing = path.is_none();
    rows.push(MenuRow::Item(
        MenuItem::call(crate::i18n::t("files.showInFolder"), move |_, cx| {
            if let Some(p) = &path {
                cx.reveal_path(p);
            }
        })
        .disabled(missing),
    ));
    rows
}
