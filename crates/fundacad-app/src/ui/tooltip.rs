//! FC1 has no tooltip class, every hint is a native `title` attribute that WebView2 draws as a small dark box.
//! This keeps that box in the theme: `--panel-2` on a `--line-strong` hairline, 12px text.

use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

/// A longer hint wraps.
const MAX_W: f32 = 360.;

pub fn look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.bg = t.panel_2;
    l.edge = t.line_strong;
    l.edge_w = BORDER;
    l.radius = R_LG;
    l.squircle = true;
    l.pad = Pad::yx(S_1, S_2);
    l.text = FS_12;
    l.shadow = t.shadow_2.clone();
    l
}

pub struct Tooltip(SharedString);

impl Tooltip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Tooltip(text.into())
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        // The box sits in an outer div, GPUI ignores a margin on the root and would draw the hint under the pointer.
        let tip = div().child(
            look(&t).apply(div()).m_3().max_w(px(MAX_W)).debug_selector(|| "tooltip-box".into()).child(self.0.clone()),
        );
        crate::motion::tip_in("tooltip-in", tip)
    }
}

impl RenderOnce for Tip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        look(&t).apply(div()).child(self.0)
    }
}

/// The tooltip box drawn inline, for the gallery.
#[derive(IntoElement)]
pub struct Tip(pub SharedString);

/// For `.tooltip(text("..."))` on any stateful element, the one way screens build a tooltip.
pub fn text(tip: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let tip = tip.into();
    move |_, cx| cx.new(|_| Tooltip(tip.clone())).into()
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;
