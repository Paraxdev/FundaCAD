//! Shared building blocks drawn from theme tokens; floating surfaces occlude the 3D view. Each kit component has
//! its own module, its style a pure function of theme and [`look::Status`], see docs/ui-kit.md.

// The kit ships ahead of its callers, phase 2 of docs/ui-kit.md moves the screens onto it.
#[allow(dead_code)]
pub mod button;
#[allow(dead_code)]
pub mod card;
#[allow(dead_code)]
pub mod chip;
#[allow(dead_code)]
pub mod choice_list;
pub mod colour;
pub mod colour_picker;
#[allow(dead_code)]
pub mod compact;
pub mod controls;
#[allow(dead_code)]
pub mod field;
#[cfg(feature = "shot")]
pub mod gallery;
#[allow(dead_code)]
pub mod icon_button;
#[allow(dead_code)]
pub mod key_chip;
#[allow(dead_code)]
pub mod look;
#[allow(dead_code)]
pub mod menu;
#[allow(dead_code)]
pub mod popover;
#[allow(dead_code)]
pub mod prefs_card;
#[allow(dead_code)]
pub mod rail_button;
pub mod reach;
#[allow(dead_code)]
pub mod rows;
#[allow(dead_code)]
pub mod section;
#[allow(dead_code)]
pub mod select;
#[allow(dead_code)]
pub mod tabs;
#[allow(dead_code)]
pub mod toggle;
#[allow(dead_code)]
pub mod tokens;
#[allow(dead_code)]
pub mod tooltip;

#[cfg(test)]
thread_local!(static FINGERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Lays out and words this test's thread for fingers, as Android is.
#[cfg(test)]
pub(crate) fn use_fingers() {
    FINGERS.set(true);
}

/// Whether a tool should describe taps and drags.
pub fn touch_prompt() -> bool {
    cfg!(target_os = "android") || matches!(gpui::last_pointer(), gpui::PointerKind::Touch | gpui::PointerKind::Pen)
}

/// Where a menu or box asked for at the pointer opens. After a tap there is no pointer, so the middle.
pub fn pointer_or_middle(window: &gpui::Window) -> gpui::Point<gpui::Pixels> {
    let all = gpui::Bounds::new(gpui::Point::default(), window.viewport_size());
    let at = window.mouse_position();
    if all.contains(&at) {
        at
    } else {
        all.center()
    }
}

/// Whether what is pressed must be big enough for a finger.
pub fn for_fingers(_: &gpui::App) -> bool {
    fingers()
}

/// `for_fingers` where there is no app at hand, as in the text of a line.
pub fn fingers() -> bool {
    #[cfg(test)]
    if FINGERS.get() {
        return true;
    }
    #[cfg(feature = "shot")]
    {
        static SHOT: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| crate::shot::insets().is_some());
        if *SHOT {
            return true;
        }
    }
    cfg!(target_os = "android")
}

#[cfg(test)]
#[path = "frost_tests.rs"]
mod frost_tests;
#[cfg(test)]
#[path = "icon_tests.rs"]
mod icon_tests;
#[cfg(test)]
#[path = "radius_tests.rs"]
mod radius_tests;
#[cfg(test)]
#[path = "ratchet_tests.rs"]
mod ratchet_tests;

// Phase 2 moves the screens onto these, until then only the gallery uses some.
#[allow(unused_imports)]
pub use {
    button::{Button, Variant},
    card::Card,
    chip::{Chip, Tone},
    choice_list::{Choice, ChoiceList, OptRow},
    controls::{Checkbox, Segmented, Slider},
    field::Field,
    icon_button::IconButton,
    key_chip::KeyChip,
    look::{Control, Status},
    menu::{Menu, MenuItem},
    popover::Popover,
    prefs_card::PrefsCard,
    rail_button::RailButton,
    rows::{InspectorRow, ListRow},
    section::SectionHeader,
    select::Select,
    tabs::Tabs,
    toggle::{Switch, Toggle},
};

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;

use crate::motion::{self, mix, Transition};
use crate::theme::{line_normal, Rgb, Theme, FLOAT_CHIP_RADIUS, FLOAT_RADIUS, FLOAT_TILE_RADIUS, R_MD};
use crate::viewport::{Frost, Viewport};

thread_local! {
    /// The glass surfaces prepainted this frame, which `frost_flush` hands to the viewport.
    static FROSTS: RefCell<Vec<Frost>> = const { RefCell::new(Vec::new()) };
}

/// Reports the bounds of the surface it sits in, to be blurred behind in the viewport. `outset` reaches the border box.
pub fn frost(radius: f32, outset: f32) -> Canvas<()> {
    canvas(
        move |bounds, window, _| {
            let alpha = window.element_opacity();
            // A list draws only part of a card it cuts off, so only that part is blurred.
            let bounds = bounds.intersect(&window.content_mask().bounds);
            if alpha > 0. && !bounds.is_empty() {
                let (bounds, radius) = (window.from_area(bounds), radius * window.area_zoom());
                FROSTS.with_borrow_mut(|f| f.push(Frost { bounds, radius, alpha }));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset(px(-outset))
}

/// The glass surfaces reported since the last call.
pub(crate) fn take_frosts() -> Vec<Frost> {
    FROSTS.with_borrow_mut(std::mem::take)
}

/// Last in the window's tree, so every surface has reported by the time it prepaints.
pub fn frost_flush(viewport: Entity<Viewport>) -> Canvas<()> {
    canvas(
        move |_, window, cx| {
            let frosts = take_frosts();
            // Note: a notify during a draw schedules no frame, and surfaces prepainted after this one (deferred
            // popovers, the overlay) land in the next flush, so a change asks for that frame itself. Without it a
            // closed surface's blur stayed in the view until something else redrew.
            if viewport.update(cx, |v, cx| v.set_frosted(frosts, cx)) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// Drops the glass surfaces reported this frame, for a window with no viewport to blur them, the kit gallery.
#[allow(dead_code)]
pub fn frost_drop() -> Canvas<()> {
    canvas(
        |_, _, _| {
            FROSTS.with_borrow_mut(Vec::clear);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// Text at a type-scale size with Chrome's `line-height: normal`.
pub fn text(t: &Theme, fs: f32) -> Div {
    div().text_size(px(fs)).line_height(line_normal(fs)).text_color(t.text)
}

pub fn row_text(label: impl Into<SharedString>) -> StyledText {
    let label = label.into();
    if label.contains(['\r', '\n']) {
        return StyledText::new(label.replace("\r\n", " ").replace(['\r', '\n'], " "));
    }
    StyledText::new(label)
}

pub fn row_label(style: Div, label: StyledText) -> Div {
    style.flex_1().min_w_0().truncate().child(label)
}

/// A bare name is the app's own icon, `plugin/name` one a plugin ships, as `printing/print`.
pub fn icon_path(name: &str) -> String {
    if name.contains('/') {
        format!("icons/{name}.svg")
    } else {
        format!("icons/app/{name}.svg")
    }
}

/// `{name}.accent.svg` beside an icon holds the part a tool changes, painted over the base in the theme accent.
pub fn accent_path(path: &str) -> Option<String> {
    path.strip_suffix(".svg").map(|stem| format!("{stem}.accent.svg"))
}

/// The theme's accent and on-accent ink as packed rgb, 0 until a theme is built.
static ICON_ACCENT: AtomicU64 = AtomicU64::new(0);

fn pack(c: Rgb) -> u64 {
    c.bytes().iter().fold(0, |v, b| v << 8 | *b as u64)
}

pub fn set_icon_accent(accent: Rgb, on_accent: Rgb) {
    ICON_ACCENT.store(1 << 48 | pack(accent) << 24 | pack(on_accent), Ordering::Relaxed);
}

fn icon_accent_ink(ink: Hsla) -> Hsla {
    match ICON_ACCENT.load(Ordering::Relaxed) {
        0 => ink,
        v => accent_ink(ink, Rgb::hex((v >> 24) as u32 & 0xff_ffff), Rgb::hex(v as u32 & 0xff_ffff)),
    }
}

/// A neutral ink takes the accent at its own alpha. A coloured ink (lit, error, warning) and the ink drawn on an
/// accent fill keep the whole icon in that ink, so state colours still read and nothing vanishes on the fill.
pub fn accent_ink(ink: Hsla, accent: Rgb, on_accent: Rgb) -> Hsla {
    let c = Rgba::from(ink);
    let chroma = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
    if chroma > 0.2 || pack(Rgb { r: c.r, g: c.g, b: c.b, a: 1. }) == pack(on_accent) {
        return ink;
    }
    Hsla { a: ink.a, ..Hsla::from(accent) }
}

/// An svg does not inherit the text colour, so an icon takes its own. gpui paints an svg as an alpha mask in one
/// colour, so the accent part of a tool icon is a second svg stacked on the base.
pub fn icon(name: &str, size: f32, color: impl Into<Hsla>) -> Div {
    let ink = color.into();
    let path = icon_path(name);
    let accent = accent_path(&path).filter(|p| crate::assets::ships(p));
    let layer = |p: String| svg().path(SharedString::from(p)).size(px(size)).text_color(ink);
    let base = div().relative().flex_none().size(px(size)).child(layer(path));
    #[cfg(test)]
    let base = {
        let selector = format!("icon-{name}");
        base.debug_selector(move || selector)
    };
    match accent {
        Some(p) => base.child(layer(p).absolute().top_0().left_0().text_color(icon_accent_ink(ink))),
        None => base,
    }
}

/// `.float-card`: a glass card over the 3D view.
pub fn float_card(t: &Theme) -> Div {
    solid_card(t).child(frost(FLOAT_RADIUS, 1.))
}

/// Puts `key`'s line in a cached input's placeholder again once the language is no longer `shown`, and returns the
/// language it now reads in.
pub fn follow_language(
    input: &Entity<InputState>,
    shown: &str,
    key: &str,
    window: &mut Window,
    cx: &mut App,
) -> Option<String> {
    let now = crate::i18n::language();
    (now != shown).then(|| {
        input.update(cx, |i, cx| i.set_placeholder(crate::i18n::t(key), window, cx));
        now
    })
}

/// A card that sets its own opaque background, so nothing behind it needs a blur.
pub fn solid_card(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .bg(t.float_bg)
        .border_1()
        .border_color(transparent_black())
        .shadow(t.float_shadow.clone())
        .occlude()
}

/// `.float-group`: the column of view controls.
pub fn float_group(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(tokens::GROUP_PAD))
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .bg(t.float_bg)
        .border_1()
        .border_color(transparent_black())
        .shadow(t.float_shadow.clone())
        .occlude()
        .child(frost(FLOAT_RADIUS, 1.))
}

/// Rounds the outer corners of band `i` of the `n` that fill a bar, as `overflow_hidden` clips to a plain rectangle.
pub fn band_end(band: Div, i: usize, n: usize, radius: f32) -> Div {
    band.when(i == 0, |d| d.rounded_l(px(radius)).squircle()).when(i + 1 == n, |d| d.rounded_r(px(radius)).squircle())
}

/// `.rail-tile`: one glass tile of the tool rail.
pub fn tile(t: &Theme, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(FLOAT_TILE_RADIUS))
        .squircle()
        .bg(t.float_tile_bg)
        .shadow(t.float_shadow.clone())
        .text_color(t.text)
        .occlude()
        .child(frost(FLOAT_TILE_RADIUS, 0.))
}

/// `.rail-pill` and chips: the small glass label beside a tile.
pub fn chip(t: &Theme) -> Div {
    div()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .bg(t.float_chip_bg)
        .shadow(t.float_shadow.clone())
        .occlude()
        .child(frost(FLOAT_CHIP_RADIUS, 0.))
}

/// A square icon button, `IconButton` in the Vue app, its wash and icon colour eased over --t-fast.
pub fn icon_button(
    t: &Theme,
    id: impl Into<ElementId>,
    name: &str,
    box_size: f32,
    icon_size: f32,
    color: impl Into<Hsla>,
) -> Transition<Stateful<Div>> {
    let (hover, hover_text, color) = (t.raised, t.text, color.into());
    let id = id.into();
    let name = SharedString::from(name.to_string());
    let el = div()
        .id(id.clone())
        .size(px(t.hit(box_size)))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_MD))
        .squircle();
    motion::hover(id, el, move |mut d, m| {
        let base = motion::base_bg(&mut d);
        d.bg(mix(base, hover, m.hover)).child(icon(&name, icon_size, mix(color, hover_text, m.hover)))
    })
}

/// A small outlined text button, `.tgt-clear`, its colour and edge eased to the accent under the pointer while `live`.
pub fn clear_button<E: Styled + IntoElement + 'static>(
    id: impl Into<ElementId>,
    t: &Theme,
    live: bool,
    el: E,
) -> Transition<E> {
    let rest = motion::Paint::new(Rgb::TRANSPARENT, t.text_dim, t.line_strong);
    let hot = if live { motion::Paint::new(Rgb::TRANSPARENT, t.accent_hot, t.accent) } else { rest };
    motion::tinted(id, el, false, rest, hot, rest)
}

/// The round minus of a picked row, `.tgt-remove`, its glyph eased to the error colour under the pointer.
pub fn remove_button<E: Styled + ParentElement + IntoElement + 'static>(
    id: impl Into<ElementId>,
    t: &Theme,
    el: E,
) -> Transition<E> {
    let (mute, error) = (t.text_mute, t.error);
    motion::hover(id, el, move |d, m| d.child(icon("minus", 14., mix(mute, error, m.hover))))
}
