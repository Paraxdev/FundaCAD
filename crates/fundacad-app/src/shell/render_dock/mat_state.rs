//! What the Material tab keeps between frames: the fields' scroll, the sections folded and the library's height.

#[cfg(test)]
#[path = "mat_state_tests.rs"]
mod tests;

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};

use gpui::*;
use serde::{Deserialize, Serialize};

use super::mat_tiles::{ABOVE_TILES, TILE_GAP, TILE_H, TILE_PICTURE};
use crate::theme::{Theme, R_PILL, S_1, S_3, S_6};

const SETTING: &str = "materialPanel";
/// The first row of tiles shows at least a part of its pictures.
const MIN_LIBRARY: f32 = ABOVE_TILES + S_1 + TILE_PICTURE * LEAST_PEEK;
/// How much of the next row's pictures says that there is more, as a share of their height, and the least where the
/// window is low.
const PEEK: f32 = 0.3;
const LEAST_PEEK: f32 = 0.1;
/// What the title bar, the tabs, the head, a few fields and the foot need under the library.
const BELOW_LIBRARY: f32 = 470.;
const DIVIDER_H: f32 = 12.;

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The sections folded or opened by hand, by their key.
    open: BTreeMap<String, bool>,
    library: Option<f32>,
}

impl Global for Kept {}

pub(super) struct Fields {
    pub scroll: ScrollHandle,
    of: Option<String>,
    /// Sections whose amount was touched, which stay open at 0 so a drag does not fold what it is on.
    held: HashSet<String>,
}

impl Global for Fields {}

/// The linked inputs whose source is folded, by material and input.
#[derive(Default)]
struct FoldedSources(HashSet<String>);

impl Global for FoldedSources {}

pub(super) fn source_folded(key: &str, cx: &App) -> bool {
    cx.try_global::<FoldedSources>().is_some_and(|f| f.0.contains(key))
}

pub(super) fn fold_source(key: &str, cx: &mut App) {
    let f = &mut cx.default_global::<FoldedSources>().0;
    if !f.remove(key) {
        f.insert(key.to_string());
    }
    cx.refresh_windows();
}

thread_local! {
    static WINDOW_H: Cell<f32> = const { Cell::new(900.) };
    static LIBRARY_TOP: Cell<f32> = const { Cell::new(0.) };
    static LIBRARY_H: Cell<f32> = const { Cell::new(0.) };
    static DRAG: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Runs before the tab is drawn. Another material than last time starts its fields at their top. True when there were
/// no fields before, so the library gives up room to them now.
pub(super) fn ensure(edited: Option<&str>, window: &Window, cx: &mut App) -> bool {
    WINDOW_H.set(crate::shell::layout::window_h(window).into());
    if !cx.has_global::<Kept>() {
        let kept = crate::settings::get::<Kept>(cx, SETTING).unwrap_or_default();
        cx.set_global(kept);
        cx.set_global(Fields { scroll: ScrollHandle::new(), of: None, held: HashSet::new() });
    }
    let fields = cx.global_mut::<Fields>();
    let came = fields.of.is_none() && edited.is_some();
    if fields.of.as_deref() != edited {
        fields.scroll.set_offset(Point::default());
        fields.of = edited.map(str::to_string);
        fields.held.clear();
    }
    came
}

/// Whether a section shows its rows: as it was left by hand, else while it does something.
pub(super) fn is_open(key: &str, live: bool, cx: &App) -> bool {
    let by_hand = cx.try_global::<Kept>().and_then(|k| k.open.get(key).copied());
    by_hand.unwrap_or_else(|| live || cx.try_global::<Fields>().is_some_and(|f| f.held.contains(key)))
}

pub(super) fn set_open(key: &str, open: bool, cx: &mut App) {
    cx.default_global::<Kept>().open.insert(key.to_string(), open);
    keep(cx);
}

pub(super) fn hold_open(key: &str, cx: &mut App) {
    if cx.has_global::<Fields>() {
        cx.global_mut::<Fields>().held.insert(key.to_string());
    }
}

fn keep(cx: &mut App) {
    let kept = cx.default_global::<Kept>().clone();
    crate::settings::set(cx, SETTING, &kept);
    cx.refresh_windows();
}

/// The nearest height to `want` whose lower edge crosses the tiles in their pictures, so no label is cut. `above` is
/// what stands over the first row of tiles.
pub(super) fn whole_labels(want: f32, above: f32) -> f32 {
    let step = TILE_H + TILE_GAP;
    let into = want - above;
    if into <= 0. {
        return want;
    }
    let row = (into / step).floor();
    let at = into - row * step;
    let (lo, hi) = (S_1 + TILE_PICTURE * PEEK, S_1 + TILE_PICTURE * 0.8);
    above + row * step + at.clamp(lo, hi)
}

/// The library's height, dragged or a share of the window that shows a whole row of tiles where there is room.
pub(super) fn library_height(cx: &App) -> f32 {
    let window = WINDOW_H.get();
    let most = (window - BELOW_LIBRARY).max(MIN_LIBRARY);
    match cx.try_global::<Kept>().and_then(|k| k.library) {
        Some(h) => h.clamp(MIN_LIBRARY, most),
        None => {
            let row = |peek: f32| ABOVE_TILES + TILE_H + TILE_GAP + S_1 + TILE_PICTURE * peek;
            let least = if row(LEAST_PEEK) <= most { row(PEEK).min(most) } else { MIN_LIBRARY };
            whole_labels((window * 0.33).clamp(least, most), ABOVE_TILES).min(most)
        }
    }
}

/// Notes where the library starts, which a drag of the divider measures from.
pub(super) fn library_top() -> impl IntoElement {
    canvas(
        |b, _, _| {
            LIBRARY_TOP.set(b.top().into());
            LIBRARY_H.set(b.size.height.into());
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// The band between the library and the material, dragged to give either more room.
pub(super) fn divider(t: &Theme) -> AnyElement {
    let follow = canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|e: &MouseMoveEvent, phase, _, cx| {
                let Some(grab) = DRAG.get().filter(|_| phase == DispatchPhase::Bubble) else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    DRAG.set(None);
                    return keep(cx);
                }
                let most = (WINDOW_H.get() - BELOW_LIBRARY).max(MIN_LIBRARY);
                let h = f32::from(e.position.y) - grab - LIBRARY_TOP.get();
                cx.default_global::<Kept>().library = Some(h.clamp(MIN_LIBRARY, most));
                cx.refresh_windows();
            });
            window.on_mouse_event(|_: &MouseUpEvent, _, _, cx| {
                if DRAG.take().is_some() {
                    keep(cx);
                }
            });
        },
    )
    .absolute()
    .size_full();
    let name = SharedString::from("rd-mat-divider");
    let grip = div().w(px(S_6)).h(px(S_1)).rounded(px(R_PILL)).bg(t.line_strong);
    let el = div()
        .id(name.clone())
        .debug_selector(|| "rd-mat-divider".into())
        .relative()
        .flex_none()
        .h(px(DIVIDER_H))
        .px(px(S_3))
        .flex()
        .items_center()
        .justify_center()
        .cursor_row_resize()
        .child(grip)
        .child(follow)
        .on_click(|e, _, cx| {
            if e.click_count() == 2 {
                cx.default_global::<Kept>().library = None;
                keep(cx);
            }
        })
        .on_mouse_down(MouseButton::Left, |e, _, _| DRAG.set(Some(grab_of(e.position.y.into()))));
    crate::motion::hover_wash(name, el, crate::motion::Wash::bg(t.hover_wash)).into_any_element()
}

/// How far under the library's edge the divider was taken hold of.
fn grab_of(y: f32) -> f32 {
    (y - LIBRARY_TOP.get() - LIBRARY_H.get()).clamp(0., DIVIDER_H)
}
