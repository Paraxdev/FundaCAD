//! FC1 src/styles/_tokens.scss, plus the literal sizes its shared classes repeat. Every name is FC1's token with
//! `--` dropped and `-` turned to `_`, so `--float-tile-radius` is `FLOAT_TILE_RADIUS`. Colours live in the theme,
//! see [`Fc1Colors`] for the ones the theme derives here.

use gpui::{point, px, BoxShadow, FontWeight};

pub use crate::theme::tokens::*;
use crate::theme::{Mode, Rgb, Theme};

/// Every border in FC1 is `1px solid`.
pub const BORDER: f32 = 1.;
/// `.float-tab.active::after` and `.opt-row.selected::before`, the accent bars.
pub const BAR: f32 = 2.;

/// `:focus-visible` in _base.scss, `0 0 0 2px var(--bg), 0 0 0 4px var(--accent-glow)`.
pub const FOCUS_GAP: f32 = 2.;
/// `.param-row input:focus` and `.param-switch input:focus-visible`, `0 0 0 3px var(--accent-tint)`.
pub const FIELD_RING: f32 = 3.;

/// `font-size` values the shared classes repeat. FC1 has no type-scale tokens, these carry the class that sets each.
/// `.dim-field` caption.
pub const FS_9: f32 = 9.;
/// `.key-chip kbd`, `.home-badge`, `.ctx-caret`.
pub const FS_10: f32 = 10.;
/// `.rail-sub`, `.sm-section`.
pub const FS_10_5: f32 = 10.5;
/// `.sm-select`, `.sm-input`, `.opt-hint`, `.ctx-key`, `.sm-hint`.
pub const FS_11: f32 = 11.;
/// `.ft-state`, `.param-note`.
pub const FS_11_5: f32 = 11.5;
/// `button`, `.btn`, `.param-row label`, `.param-row input`, `.choice-check`.
pub const FS_12: f32 = 12.;
/// `.opt-row`, `.ctx-item`, `.float-tab`, `.float-toggle`, `.rail-label`, `.pop-section`, `.pref-hint`.
pub const FS_12_5: f32 = 12.5;
/// The body, `.float-card-title`, the `.pref-card` controls.
pub const FS_13: f32 = 13.;
/// `.modal-head h2`, `.pref-title`.
pub const FS_14: f32 = 14.;
/// `.prefs-pane-title`.
pub const FS_18: f32 = 18.;

/// `line-height` ratios FC1 sets beside `normal`, see [`line_normal`].
/// `.rail-sub`.
pub const LH_1_2: f32 = 1.2;
/// `.rail-label`.
pub const LH_1_25: f32 = 1.25;
/// `.param-note`.
pub const LH_1_35: f32 = 1.35;
/// `.pop-note`.
pub const LH_1_45: f32 = 1.45;
/// `.pref-hint`, `.pref-warning`.
pub const LH_1_5: f32 = 1.5;
/// `.key-chip kbd`, `font: 600 10px/16px`.
pub const LH_KBD: f32 = 16.;

/// `font-weight: 500` of the bare `button`.
pub const W_500: FontWeight = W_MEDIUM;
/// `font-weight: 600`, titles, tabs, labels. The app ships no 600 face, see [`W_SEMIBOLD`].
pub const W_600: FontWeight = W_SEMIBOLD;
/// `.icon-btn-badge`, `font: 700 9px`.
pub const W_700: FontWeight = W_BOLD;

/// FC1's off-scale `6px` gap and padding: `.rail-btn`, `.rail-line`, `.float-toggle` and `.float-card-head`.
pub const S_1_5: f32 = 6.;
/// FC1's off-scale `10px`: `.float-toggle` gap, `.pop-rule` margin, `.float-card-head` padding.
pub const S_2_5: f32 = 10.;
/// `.opt-row`, `padding: 7px var(--s-3)`.
pub const OPT_ROW_PAD_Y: f32 = 7.;
/// `.rail-pill`, `padding: 3px 9px` under the glass finish, and `min-height: 28px`.
pub const RAIL_PILL_PAD: (f32, f32) = (3., 9.);
pub const RAIL_PILL_MIN_H: f32 = 28.;
/// `.float-card-head`, `padding: 10px 10px 6px 14px`, the one side off the scale.
pub const CARD_HEAD_PAD_L: f32 = 14.;
/// The icon of a rail tile, and of a tile in the tighter column a low window gets.
pub const RAIL_ICON: f32 = 30.;
pub const RAIL_ICON_COMPACT: f32 = 26.;
/// The height of the tool rail as a bar over the view, a tile and half a gap around it.
pub const RAIL_BAR: f32 = 52.;
/// The icon of a step in the History, and of a tool or a body in a menu or a list.
pub const STEP_ICON: f32 = 22.;
pub const ROW_ICON: f32 = 20.;

/// `.rail-pill`, `.opt-row`, `.float-toggle`, `.pref-seg` corners.
pub const R_ROW: f32 = 12.;
/// `.pref-card`.
pub const R_CARD: f32 = 20.;

/// `.icon-btn`, `.float-card-close`, `.float-card-more` and the `.float-toggle` sizes.
pub const ICON_BTN: f32 = 40.;
pub const CARD_BTN: f32 = 28.;
/// `.pref-card .sm-select`, `.pref-seg > button`, `.pref-card .btn` heights.
pub const PREF_CONTROL: f32 = 30.;
/// `.ft-switch`.
pub const FT_SWITCH_W: f32 = 36.;
pub const FT_SWITCH_H: f32 = 20.;
pub const FT_KNOB: f32 = 14.;
/// `.param-switch .track`.
pub const PARAM_SWITCH_W: f32 = 30.;
pub const PARAM_SWITCH_H: f32 = 17.;
pub const PARAM_KNOB: f32 = 13.;
/// `.icon-btn-badge`: `top: 3px; right: 3px; padding: 0 3px`, and `font: 700 9px/14px`, also its height.
pub const BADGE_INSET: f32 = 3.;
pub const LH_BADGE: f32 = 14.;
/// `.param-row`, `grid-template-columns: minmax(0, 1fr) minmax(0, 120px)`.
pub const PARAM_VALUE_W: f32 = 120.;
/// `.float-popover` and `.float-popover.select-pop`, `.context-menu` minimum widths.
pub const POPOVER_MIN_W: f32 = 220.;
pub const SELECT_POP_MIN_W: f32 = 180.;
/// `.float-popover.select-pop { max-height: min(60vh, 360px) }`, the 360px half.
pub const SELECT_POP_MAX_H: f32 = 360.;
/// The padding of a select list or a context menu, which insets its rows from the edge.
pub const FLOAT_LIST_PAD: f32 = S_2;
/// A row's radius is its list's less the inset from the outer edge, so the corners nest.
pub const OPT_ROW_RADIUS: f32 = inner_radius(FLOAT_RADIUS, FLOAT_LIST_PAD + BORDER);
pub const MENU_ITEM_RADIUS: f32 = inner_radius(FLOAT_TILE_RADIUS, FLOAT_LIST_PAD + BORDER);
/// The padding of `.float-group`, the column of view controls.
pub const GROUP_PAD: f32 = 3.;
pub const MENU_MIN_W: f32 = 168.;
/// A dense menu row, as the tool rail's flyouts list their tools.
pub const MENU_DENSE_ROW: f32 = 32.;
/// `opacity` of a disabled control: `.float-card-more:disabled`, `.opt-row.disabled`, `.ctx-item.disabled`,
/// `.float-tab:disabled`, `.rail-btn.disabled`.
pub const DISABLED: f32 = 0.45;
/// `.icon-btn.disabled`.
pub const DISABLED_ICON: f32 = 0.38;
/// `.select-trigger:disabled`.
pub const DISABLED_SELECT: f32 = 0.5;
/// `.param-switch input:disabled + .track`.
pub const DISABLED_SWITCH: f32 = 0.55;

/// `--z-*`. GPUI paints in tree order, these rank the deferred layers of the overlay host.
pub const Z_FLOAT: usize = 20;
pub const Z_POPOVER: usize = 200;
pub const Z_MENU: usize = 3000;
pub const Z_MODAL: usize = 4000;
pub const Z_GUIDE: usize = 4500;
pub const Z_TOAST: usize = 5000;

/// A CSS box-shadow. GPUI's blur_radius is the Gaussian sigma, CSS blur is two sigma.
pub fn css_shadow(x: f32, y: f32, blur: f32, spread: f32, c: Rgb) -> BoxShadow {
    BoxShadow {
        color: c.into(),
        offset: point(px(x), px(y)),
        blur_radius: px(blur / 2.),
        spread_radius: px(spread),
        inset: false,
    }
}

/// `--shadow-1: none`. --shadow-2, --shadow-3, --shadow-pill and --float-shadow are `Theme` fields, since light
/// mode inks them in the text colour.
pub const SHADOW_1: [BoxShadow; 0] = [];

/// The one focus outline: `outline: var(--focus-ring-width) solid var(--accent)` past a gap in the background color.
pub fn focus_outline(t: &Theme) -> Vec<BoxShadow> {
    vec![css_shadow(0., 0., 0., FOCUS_GAP + t.focus_ring_width, t.accent), css_shadow(0., 0., 0., FOCUS_GAP, t.bg)]
}

/// [`focus_outline`] drawn inside the edge, for an item its row would clip.
pub fn focus_inset(t: &Theme) -> BoxShadow {
    BoxShadow { inset: true, ..css_shadow(0., 0., 0., t.focus_ring_width, t.accent) }
}

/// The colour tokens of _tokens.scss the theme has no field for, derived as FC1 does.
pub trait Fc1Colors {
    /// `--accent-glow`, the accent at 35%, the same in every palette (ui/theme.ts).
    fn accent_glow(&self) -> Rgb;
    /// `--float-line`, the hairline round glass.
    fn float_line(&self) -> Rgb;
    /// The `#3d4452` that `button:hover`, `.sm-select:hover` and `.param-row input:hover` turn the edge to.
    fn edge_hover(&self) -> Rgb;
    /// `--glass-sheen`, the top stop of its gradient.
    fn glass_sheen(&self) -> Rgb;
    /// `.opt-row:hover`, `rgba(255, 255, 255, 0.05)`.
    fn row_hover(&self) -> Rgb;
    /// `.float-toggle:hover`, `rgba(255, 255, 255, 0.04)`.
    fn toggle_hover(&self) -> Rgb;
    /// `.key-chip kbd` under the glass finish, `rgba(255, 255, 255, 0.06)` on `rgba(255, 255, 255, 0.1)`.
    fn kbd_bg(&self) -> Rgb;
    fn kbd_line(&self) -> Rgb;
    /// `color-mix(in srgb, var(--accent) p, transparent)`.
    fn accent_mix(&self, p: f32) -> Rgb;
}

impl Fc1Colors for Theme {
    fn accent_glow(&self) -> Rgb {
        self.accent.alpha(0.35)
    }
    fn float_line(&self) -> Rgb {
        self.wash(0.09)
    }
    fn edge_hover(&self) -> Rgb {
        match self.mode {
            Mode::Dark => Rgb::hex(0x3d4452),
            Mode::Light => self.text_dim,
        }
    }
    fn glass_sheen(&self) -> Rgb {
        self.wash(0.07)
    }
    fn row_hover(&self) -> Rgb {
        self.wash(0.05)
    }
    fn toggle_hover(&self) -> Rgb {
        self.wash(0.04)
    }
    fn kbd_bg(&self) -> Rgb {
        self.wash(0.06)
    }
    fn kbd_line(&self) -> Rgb {
        self.wash(0.1)
    }
    fn accent_mix(&self, p: f32) -> Rgb {
        self.accent.alpha(self.accent.a * p)
    }
}

pub trait Wash {
    fn wash(&self, a: f32) -> Rgb;
}

impl Wash for Theme {
    /// FC1's white washes, inked in the text colour on a light palette where white would vanish.
    fn wash(&self, a: f32) -> Rgb {
        match self.mode {
            Mode::Dark => Rgb::WHITE.alpha(a),
            Mode::Light => self.text.alpha(a),
        }
    }
}

/// `--glass-inset`: a light top edge and a dark bottom one, inside the box.
pub fn glass_inset() -> Vec<BoxShadow> {
    let mut top = css_shadow(0., 1., 0., 0., Rgb::WHITE.alpha(0.1));
    let mut bottom = css_shadow(0., -1., 0., 0., Rgb::BLACK.alpha(0.22));
    top.inset = true;
    bottom.inset = true;
    vec![top, bottom]
}

/// `var(--glass-sheen), var(--float-bg-solid)` with the sheen averaged over the surface.
pub fn glass_solid(t: &Theme) -> Rgb {
    crate::motion::layer(t.glass_sheen().alpha(0.035), t.float_bg_solid)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
pub(crate) mod tests;

/// A plugin's side panel, where the Fasteners library floats.
pub const PLUGIN_PANEL_W: f32 = 400.;
/// The still of a plugin's shape in its panel, less on a phone, where the panel has half the height.
pub const SHAPE_H: f32 = 176.;
pub const SHAPE_H_COMPACT: f32 = 112.;
/// The caption column of a label and value readout, a fastener's spec.
pub const READOUT_LABEL_W: f32 = 96.;
