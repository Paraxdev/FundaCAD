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
#[path = "frost_tests.rs"]
mod frost_tests;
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

use gpui::*;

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
            if alpha > 0. {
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

/// A bare name is an icon of the chosen pack, `pack/name` one a plugin ships, as `printing/print`.
pub fn icon_path(name: &str) -> String {
    crate::prefs::icons::path_for(name, crate::prefs::icons::current(), crate::assets::ships)
}

/// An svg does not inherit the text colour, so an icon takes its own.
pub fn icon(name: &str, size: f32, color: impl Into<Hsla>) -> Svg {
    svg().path(SharedString::from(icon_path(name))).size(px(size)).flex_none().text_color(color)
}

/// `.float-card`: a glass card over the 3D view.
pub fn float_card(t: &Theme) -> Div {
    solid_card(t).child(frost(FLOAT_RADIUS, 1.))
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
        .p(px(3.))
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .bg(t.float_bg)
        .border_1()
        .border_color(transparent_black())
        .shadow(t.float_shadow.clone())
        .occlude()
        .child(frost(FLOAT_RADIUS, 1.))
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
