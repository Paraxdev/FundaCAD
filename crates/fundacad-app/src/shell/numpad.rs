//! Floating calculator for a numeric input. Keep focus in the real field so its edit history, preview and
//! validation are the same as when typing on a keyboard.

use crate::inspector::{self, Kind};
use crate::theme::Theme;
use crate::ui::compact::TARGET as KEY_SIZE;
use crate::ui::tokens::{FS_11, FS_14, FS_18, R_MARK, R_SM, S_1_5, S_2, W_SEMIBOLD};
use crate::ui::{compact, solid_card, text};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

#[cfg(test)]
#[path = "numpad_tests.rs"]
mod tests;

mod sketch;
pub(crate) use sketch::dimension;

const KEY: &str = "numberPad";
const GAP: f32 = 3.;
const INSET: f32 = S_2 + 1.;
const fn span(n: usize) -> f32 {
    n as f32 * (KEY_SIZE + GAP) - GAP
}
const W: f32 = span(6) + 2. * INSET;
const H: f32 = span(6) + 2. * INSET;
/// With the tabs in a column beside the digits.
const SIDE: (f32, f32) = (span(7) + 2. * INSET, span(5) + 2. * INSET);
/// A press on the value sets the caret until it moves this far, then it drags the pad.
const SLOP: f32 = 8.;
const LENGTHS: [&str; 7] = ["mm", "cm", "in", "m", "ft", "thou", "µm"];
// OK takes the last two places of the fourth row on every page.
const DIGITS: [&str; 22] =
    ["7", "8", "9", "÷", "()", "↹", "4", "5", "6", "×", "±", "C", "1", "2", "3", "−", "−Δ", "+Δ", "0", ".", "/", "+"];
const FUNCTIONS: [&str; 22] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "abs", "sqrt", "floor", "ceil", "round", "PI", "min", "max", "if",
    ",", "<", "≤", "=", "≠", "≥", ">",
];

const FRACTIONS: usize = 4;
const DENOMINATORS: [u32; 9] = [2, 4, 8, 16, 32, 64, 128, 256, 512];

/// Leave the field alone until a denominator is chosen so changing pages never commits half a fraction.
#[derive(Clone, Copy)]
struct Fraction {
    whole: Option<u32>,
    numerator: u32,
    mixed: bool,
}

impl Fraction {
    fn start(raw: &str, range: &mut std::ops::Range<usize>) -> Option<Self> {
        let single = Self { whole: None, numerator: 1, mixed: false };
        if range.start != range.end || raw.is_empty() {
            return Some(single);
        }
        let left = raw.get(..range.start)?;
        if left.ends_with(['+', '-', '*', '(']) && !raw[range.end..].starts_with(|c: char| c.is_ascii_digit()) {
            return Some(single);
        }
        // Keep the sign and any explicit unit outside the replacement.
        let text = raw.trim_end();
        let number =
            LENGTHS.iter().filter_map(|u| text.strip_suffix(*u)).min_by_key(|s| s.len()).unwrap_or(text).trim_end();
        let end = number.len();
        if range.end < end {
            return None;
        }
        let number = number.strip_prefix(['-', '+']).unwrap_or(number);
        let start = end - number.len();
        let value = match number.split_once('/') {
            Some((num, den)) if den.bytes().all(|c| c.is_ascii_digit()) => num,
            Some(_) => return None,
            None => number,
        };
        let (whole, num) = value.split_once(' ').map_or(("", value), |(w, n)| (w, n));
        let numerator = num.parse::<u32>().ok()?;
        let mixed = !whole.is_empty();
        let whole = if mixed { Some(whole.parse::<u32>().ok()?) } else { Some(numerator).filter(|n| *n > 0) };
        *range = start..end;
        Some(Self { whole, numerator: numerator.max(1), mixed })
    }

    fn toggle(&mut self) {
        if let Some(whole) = self.whole {
            self.mixed = !self.mixed;
            self.numerator = if self.mixed { 1 } else { whole };
        }
    }

    fn value(self, denominator: u32) -> String {
        let fraction = format!("{}/{denominator}", self.numerator);
        match self.whole {
            Some(n) if self.mixed => format!("{n} {fraction}"),
            _ => fraction,
        }
    }
}

#[derive(Clone)]
struct Target {
    input: WeakEntity<InputState>,
    // Tools which normally read keys from the viewport get an editing buffer until Confirm.
    scratch: Option<Entity<InputState>>,
    dimension: Option<sketch::Dimension>,
    bare: f64,
    kind: Kind,
    /// Where a draft was asked for, in the window.
    at: Point<Pixels>,
    /// The size of the area the field is in.
    zoom: f32,
}
thread_local! {
 static TARGET: RefCell<Option<Target>> = const { RefCell::new(None) };
 /// Every number field drawn so far.
 static BOUND: RefCell<HashMap<EntityId, WeakEntity<InputState>>> = RefCell::default();
 static PAGE: Cell<usize> = const { Cell::new(0) };
 static PART: Cell<Fraction> = const { Cell::new(Fraction {whole: None, numerator: 1, mixed: false}) };
 static REPLACING: Cell<bool> = const { Cell::new(false) };
 static SENDING: Cell<bool> = const { Cell::new(false) };
 static POSITION: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
 static REPEAT: RefCell<Option<Task<()>>> = const { RefCell::new(None) };
 static WALK: Cell<bool> = const { Cell::new(false) };
 static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Drag {
    from: Point<Pixels>,
    offset: Point<Pixels>,
    live: bool,
}

/// The first digit accepted from the pad replaces any previous typing in a viewport value box.
pub(crate) fn replacing() -> bool {
    REPLACING.get()
}

pub(crate) fn mode() -> usize {
    crate::settings::read::<usize>(KEY).unwrap_or_default().min(2)
}
pub(crate) fn set_mode(value: usize, cx: &mut App) {
    crate::settings::write(KEY, &value);
    if value == 2 {
        close();
    }
    cx.refresh_windows();
}

fn wanted(mode: usize, kind: PointerKind) -> bool {
    mode == 1 || mode == 0 && matches!(kind, PointerKind::Touch | PointerKind::Pen)
}
fn close() {
    TARGET.set(None);
    release();
    hold_virtual_keyboard(false);
}
/// A live field already owns the text. A viewport draft must keep receiving keys until
/// the user commits or cancels it, even when switching from touch to a physical keyboard.
pub(super) fn keyboard(key: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    if SENDING.get() {
        return false;
    }
    let Some(target) = TARGET.with_borrow(Clone::clone) else { return false };
    let Some(input) = &target.scratch else {
        close();
        window.refresh();
        return false;
    };
    let m = &key.modifiers;
    let action = match key.key.as_str() {
        "enter" => "✓",
        "escape" => "✕",
        "tab" if m.shift => "⇤",
        "tab" => "↹",
        "backspace" => "⌫",
        _ => {
            input.update(cx, |i, cx| {
                if m.control || m.platform {
                    match key.key.as_str() {
                        "a" => i.select_all(window, cx),
                        "v" => {
                            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                                i.replace_text_in_range(None, &text, window, cx);
                            }
                        }
                        _ => {}
                    }
                } else if let Some(text) =
                    key.key_char.as_deref().filter(|s| !m.alt && !s.chars().any(char::is_control))
                {
                    i.replace_text_in_range(None, text, window, cx);
                }
            });
            window.refresh();
            return true;
        }
    };
    apply(action, &target, 1., window, cx);
    true
}

/// A Tab that moves on into a number field selects what is in it, so typing replaces it.
pub(crate) fn select_on_tab(cx: &mut App) {
    cx.intercept_keystrokes(|e, window, cx| {
        let m = e.keystroke.modifiers;
        if e.keystroke.key != "tab" || m.control || m.alt || m.platform {
            return;
        }
        let from = window.focused(cx);
        window.defer(cx, move |window, cx| {
            let now = window.focused(cx).filter(|now| from.as_ref() != Some(now));
            if now.is_some() {
                crate::ui::reach::arrived(window, cx);
            }
            BOUND.with_borrow_mut(|b| b.retain(|_, i| i.upgrade().is_some()));
            let inputs: Vec<_> = BOUND.with_borrow(|b| b.values().filter_map(|i| i.upgrade()).collect());
            if let Some(input) = inputs.into_iter().find(|i| now.as_ref() == Some(&i.focus_handle(cx))) {
                input.update(cx, |i, cx| i.select_all(window, cx));
            }
        });
    })
    .detach();
}

/// Wrap only numeric inputs. Search, names and other free text still get the system keyboard.
pub(crate) fn bind<E: InteractiveElement>(el: E, input: &Entity<InputState>, kind: Kind) -> E {
    let input = input.downgrade();
    BOUND.with_borrow_mut(|b| b.insert(input.entity_id(), input.clone()));
    el.capture_any_mouse_down(move |ev, window, _| {
        if ev.button != MouseButton::Left || !wanted(mode(), last_pointer()) {
            close();
            return;
        }
        TARGET.set(Some(Target {
            input: input.clone(),
            scratch: None,
            dimension: None,
            bare: 1.,
            kind,
            at: window.from_area_at(ev.position),
            zoom: window.area_zoom(),
        }));
        PAGE.set(0);
        hold_virtual_keyboard(true);
        window.dismiss_virtual_keyboard();
        window.refresh();
    })
}

pub(super) fn release() {
    REPEAT.take();
    if DRAG.take().is_some_and(|d| d.live) {
        if let Some(pos) = POSITION.get() {
            crate::settings::write("numberPadPosition", &[pos.x.as_f32(), pos.y.as_f32()]);
        }
    }
}

/// Moving between numeric fields keeps the pad open. Walking onto a name leaves it to the system keyboard.
pub(super) fn walked(input: &Entity<InputState>, kind: Kind, window: &Window, cx: &App) {
    if WALK.get() && input.focus_handle(cx).is_focused(window) {
        WALK.set(false);
        PAGE.set(0);
        TARGET.set(Some(Target {
            input: input.downgrade(),
            scratch: None,
            dimension: None,
            bare: 1.,
            kind,
            at: Point::default(),
            zoom: super::layout::zoom(super::layout::Area::Values),
        }));
        hold_virtual_keyboard(true);
    }
}

pub(super) fn keyed(value: &str, unit: &str, at: Point<Pixels>, w: &mut Window, cx: &mut App) {
    scratch(value, unit, at, None, w, cx);
}

fn scratch(
    value: &str,
    unit: &str,
    at: Point<Pixels>,
    dimension: Option<sketch::Dimension>,
    w: &mut Window,
    cx: &mut App,
) -> bool {
    if !wanted(mode(), last_pointer()) {
        return false;
    }
    let at = w.from_area_at(at);
    let input = cx.new(|cx| InputState::new(w, cx));
    input.update(cx, |i, cx| {
        i.set_value(value.trim_end_matches('|').to_string(), w, cx);
        i.select_all(w, cx);
    });
    let bare = match unit {
        "in" => 25.4,
        "cm" => 10.,
        "m" => 1000.,
        "ft" => 304.8,
        "µm" => 0.001,
        "thou" => 0.0254,
        "rad" => 180. / std::f64::consts::PI,
        _ => 1.,
    };
    TARGET.set(Some(Target {
        input: input.downgrade(),
        scratch: Some(input),
        dimension,
        bare,
        kind: kind(unit),
        at,
        zoom: 1.,
    }));
    PAGE.set(0);
    hold_virtual_keyboard(true);
    w.dismiss_virtual_keyboard();
    w.refresh();
    true
}

/// A command may change what the draft was opened for. Only the macOS menu bar still reaches one behind the pad.
pub(crate) fn drop_draft() {
    if editing_draft() {
        close();
    }
}

pub(super) fn editing_draft() -> bool {
    TARGET.with_borrow(|target| target.as_ref().is_some_and(|t| t.scratch.is_some()))
}

struct Footprint {
    side: bool,
    /// Where the pad may start, under the compact title bar when it still fits there.
    top: f32,
    w: f32,
    h: f32,
}

fn footprint(area: compact::Layout) -> Footprint {
    let free = (area.h - area.safe.top - area.safe.bottom - 10.).max(96.);
    let wide = area.w - area.safe.left - area.safe.right >= SIDE.0 + 10.;
    let bar = if area.on && !area.tight { compact::TARGET + 1. } else { 0. };
    let (side, bar) = match free {
        f if f - bar >= H => (false, bar),
        f if wide && f - bar >= SIDE.1 => (true, bar),
        f => (wide && f < H, 0.),
    };
    let (w, h) = if side { SIDE } else { (W, H) };
    Footprint { side, top: area.safe.top + bar + 5., w, h: h.min(free) }
}

fn place(area: compact::Layout, at: Point<Pixels>, saved: Option<Point<Pixels>>) -> Point<Pixels> {
    let Footprint { top, w: width, h: height, .. } = footprint(area);
    let left = area.safe.left + 5.;
    let right = (area.w - area.safe.right - width - 5.).max(left);
    let bottom = (area.h - area.safe.bottom - height - 5.).max(top);
    let x = at.x.as_f32();
    let y = at.y.as_f32();
    let fits = |l: f32, t: f32| x < l - 32. || x > l + width + 32. || y < t - 24. || y > t + height + 24.;
    if let Some(p) = saved {
        let (l, t) = (p.x.as_f32().clamp(left, right), p.y.as_f32().clamp(top, bottom));
        if fits(l, t) {
            return point(px(l), px(t));
        }
    }
    let l = if x < area.w / 2. { right } else { left };
    let t = if y < area.h / 2. { bottom } else { top };
    point(px(l), px(t))
}

fn apply(key: &str, target: &Target, step: f64, window: &mut Window, cx: &mut App) {
    let Some(field) = target.input.upgrade() else {
        close();
        return;
    };
    if target.scratch.is_none() && !field.focus_handle(cx).is_focused(window) {
        close();
        return;
    }
    match key {
        "½" => {
            let state = field.read(cx);
            let Some(part) = Fraction::start(&state.value().to_string(), &mut state.selected_range()) else { return };
            PART.set(part);
            PAGE.set(FRACTIONS);
        }
        "smaller" | "larger" | "mixed" => {
            let mut part = PART.get();
            match key {
                "smaller" => part.numerator = part.numerator.saturating_sub(1).max(1),
                "larger" => part.numerator = part.numerator.saturating_add(1),
                _ => part.toggle(),
            }
            PART.set(part);
        }
        "✓" | "✕" | "↹" | "⇤" => {
            if let Some(dim) = &target.dimension {
                dim.finish(key, &field, window, cx);
                return;
            }
            // Only the typed value is given up, the tool's own Cancel drops the operation.
            if key == "✕" && target.scratch.is_some() {
                close();
                super::render_dock::value_field::cancel(cx);
                window.refresh();
                return;
            }
            let action = match key {
                "✓" => "enter",
                "✕" => "escape",
                "⇤" => "shift-tab",
                _ => "tab",
            };
            let typed = if target.scratch.is_some() {
                let raw = field.read(cx).value().to_string();
                let Ok(n) = inspector::parse_in(target.kind, &raw, target.bare) else { return };
                Some((n / target.bare).to_string())
            } else {
                None
            };
            close();
            window.defer(cx, move |w, cx| {
                SENDING.set(true);
                if let Some(typed) = typed {
                    for (i, c) in typed.chars().enumerate() {
                        REPLACING.set(i == 0);
                        let mut k = Keystroke::parse("0").unwrap();
                        k.key = c.to_string();
                        k.key_char = Some(k.key.clone());
                        w.dispatch_keystroke(k, cx);
                        REPLACING.set(false);
                    }
                }
                WALK.set(action.ends_with("tab"));
                w.dispatch_keystroke(Keystroke::parse(action).unwrap(), cx);
                WALK.set(false);
                SENDING.set(false);
                w.refresh();
            });
        }
        _ => field.update(cx, |i, cx| {
            let raw = i.value().to_string();
            let mut range = i.selected_range();
            let mut inside = false;
            let token = match key {
                k if k.starts_with('/') && k.len() > 1 => {
                    let part = PART.get();
                    if Fraction::start(&raw, &mut range).is_none() {
                        return;
                    }
                    if k == "/custom" {
                        format!("{}/", part.numerator)
                    } else {
                        let Ok(den) = k[1..].parse() else { return };
                        part.value(den)
                    }
                }
                "C" => {
                    range = 0..raw.len();
                    String::new()
                }
                "⌫" => {
                    if range.is_empty() {
                        range.start = raw[..range.start].char_indices().next_back().map_or(0, |(j, _)| j);
                    }
                    String::new()
                }
                "±" => {
                    range = 0..raw.len();
                    if target.kind == Kind::Length && inspector::parse::length_literal(&raw) {
                        let value = raw.trim();
                        match value.strip_prefix('-') {
                            Some(body) => body.trim_start().into(),
                            None => format!("-{}", value.strip_prefix('+').unwrap_or(value)),
                        }
                    } else if let Some(body) = raw.strip_prefix("-(").and_then(|v| v.strip_suffix(')')) {
                        body.into()
                    } else {
                        format!("-({raw})")
                    }
                }
                "−Δ" | "+Δ" => {
                    let Ok(value) = inspector::parse_in(target.kind, &raw, target.bare) else { return };
                    range = 0..raw.len();
                    let delta = if target.kind == Kind::Length { step } else { 1. };
                    crate::prefs::units::display_round(
                        (if key == "+Δ" { value + delta } else { value - delta }) / target.bare,
                    )
                    .to_string()
                }
                "()" => {
                    let left = &raw[..range.start];
                    let open = left.matches('(').count() > left.matches(')').count();
                    let decimal = crate::i18n::decimal_mark();
                    let ended = left
                        .trim_end()
                        .ends_with(|c: char| c.is_alphanumeric() || matches!(c, ')' | '.') || c == decimal);
                    if range.is_empty() && open && ended {
                        // A function brings its own closing bracket, step over it.
                        range.end += usize::from(raw[range.end..].starts_with(')'));
                        ")".into()
                    } else {
                        "(".into()
                    }
                }
                "÷" => "/".into(),
                "×" => "*".into(),
                "−" => "-".into(),
                "≤" => "<=".into(),
                "≥" => ">=".into(),
                "=" => "==".into(),
                "≠" => "!=".into(),
                name if FUNCTIONS[..15].contains(&name) && name != "PI" => {
                    inside = true;
                    format!("{name}()")
                }
                other => other.strip_prefix('@').unwrap_or(other).to_owned(),
            };
            let cursor = range.start + token.len();
            i.set_selected_range(range, cx);
            i.replace_text_in_range(None, &token, window, cx);
            if inside {
                i.set_selected_range(cursor - 1..cursor - 1, cx);
            }
            if PAGE.get() != 0 {
                PAGE.set(0);
            }
        }),
    }
    window.refresh();
}

pub(super) fn view(t: &Theme, step: f64, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let target = TARGET.with_borrow(Clone::clone)?;
    let Some(input) =
        target.input.upgrade().filter(|i| target.scratch.is_some() || i.focus_handle(cx).is_focused(window))
    else {
        close();
        return None;
    };
    let state = input.read(cx);
    let raw = state.value().to_string();
    let caret = state.cursor();
    let mut selection = state.selected_range();
    let result = inspector::parse_in(target.kind, &raw, target.bare);
    let color = if result.is_err() { t.error } else { t.accent_hot };
    let answer = result.map_or_else(
        |e| e,
        |n| match target.kind {
            Kind::Length => crate::prefs::units::current().spell_length(n),
            _ => format!("{}{}", crate::prefs::units::display_round(n), target.kind.unit()),
        },
    );
    let at = if target.scratch.is_some() { target.at } else { state.input_bounds().center().map(|v| v * target.zoom) };
    let saved = POSITION
        .get()
        .or_else(|| crate::settings::read::<[f32; 2]>("numberPadPosition").map(|[x, y]| point(px(x), px(y))));
    let Footprint { side, w: pad_width, h: pad_height, .. } = footprint(compact::now());
    let pos = place(compact::now(), at, saved);
    // Preserve the last row of keys when the gesture bar takes a few extra pixels.
    let edge = S_2.min(((pad_height - span(if side { 5 } else { 6 })) - 2.) / 2.).max(0.);
    let mut display = raw.clone();
    if display.is_char_boundary(caret) {
        display.insert(caret, '│');
    }
    let drag = div()
        .id("number-pad-grip")
        .debug_selector(|| "number-pad-grip".into())
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        // No lower than the first row of keys, which is painted below it.
        .h(px(edge))
        .flex()
        .justify_center()
        .items_center()
        .cursor_grab()
        .child(div().w(px(32.)).h(px(4.)).rounded(px(R_MARK)).squircle().bg(t.text_mute.fade(0.5)))
        .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            DRAG.set(Some(Drag { from: ev.position, offset: ev.position - pos, live: true }));
        });
    let run = TextRun {
        len: raw.len(),
        font: font(crate::theme::UI_FONT),
        color: Default::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(raw.clone().into(), px(FS_18), &[run], None);
    let width = span(4);
    let start = pos.x + px(INSET + KEY_SIZE + GAP + if side { KEY_SIZE + GAP } else { 0. });
    // Keep the insertion point visible on long expressions.
    let scroll = (shaped.x_for_index(caret) - px(width - FS_18)).max(px(0.));
    let field = text(t, FS_18)
        .id("number-pad-value")
        .w(px(width))
        .h(px(KEY_SIZE))
        .flex()
        .flex_col()
        .justify_center()
        .overflow_hidden()
        .child(div().whitespace_nowrap().ml(-scroll).child(display))
        .child(div().text_size(px(FS_11)).text_color(color).truncate().child(answer))
        .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            DRAG.set(Some(Drag { from: ev.position, offset: ev.position - pos, live: false }));
            let p = shaped.closest_index_for_x(ev.position.x - start + scroll);
            if PAGE.get() == FRACTIONS {
                PAGE.set(0);
            }
            input.update(cx, |i, cx| i.set_selected_range(p..p, cx));
            w.refresh();
        });
    let key = |s: &str, id: usize, label: String, width: f32| {
        let target = target.clone();
        // Keep parameter names such as C and fx distinct from pad commands.
        let token = if id >= 100 { format!("@{s}") } else { s.to_owned() };
        let selected = id < 3 && PAGE.get() == id || id == 5 && PAGE.get() == 3 || id == 43 && PART.get().mixed;
        let operator = matches!(s, "÷" | "×" | "−" | "+" | "/" | "½" | "smaller" | "larger");
        let digit = s.len() == 1 && (s.as_bytes()[0].is_ascii_digit() || matches!(s, "." | ","));
        let fill = match s {
            "✓" => t.accent,
            _ if selected || operator => t.accent.mix(if selected { 0.24 } else { 0.12 }, t.raised),
            _ if digit || id >= 100 || (44..53).contains(&id) => t.raised,
            _ if id < 6 || s == "⌫" => t.float_bg_solid,
            _ => t.text.mix(0.06, t.raised),
        };
        let ink = match s {
            "✓" => t.on_accent,
            _ if selected || operator => t.accent_hot,
            _ if id < 6 => t.text_mute,
            _ => t.text,
        };
        let hot = ink.mix(0.09, fill);
        let down = ink.mix(0.18, fill);
        let glyph = match s {
            "✕" => Some("close"),
            "✓" => Some("check"),
            "↹" => Some("caretRight"),
            "…" => Some("more"),
            _ => None,
        };
        let size = if digit || operator || s == "⌫" {
            FS_18
        } else if label.chars().count() > 4 {
            12.
        } else {
            FS_14
        };
        let button = text(t, size)
            .id(("pad-key", id))
            .debug_selector(move || format!("pad-key-{id}"))
            .w(px(width))
            .h(px(KEY_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_SM))
            .squircle()
            .bg(fill)
            .text_color(ink)
            .active(move |d| d.bg(down))
            .gap(px(S_1_5))
            .when(selected || digit || operator || s == "✓", |d| d.font_weight(W_SEMIBOLD))
            .children(glyph.map(|g| crate::ui::icon(g, FS_18, ink)))
            .when(glyph.is_none() || s == "✓", |d| d.child(div().truncate().child(label)))
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                match token.as_str() {
                    "123" => PAGE.set(0),
                    "fx" => PAGE.set(1),
                    "𝑥" => PAGE.set(2),
                    "…" => PAGE.set(if PAGE.get() == 3 { 0 } else { 3 }),
                    _ => {
                        apply(&token, &target, step, w, cx);
                        if matches!(token.as_str(), "⌫" | "+Δ" | "−Δ") {
                            let token = token.clone();
                            let target = target.clone();
                            REPEAT.set(Some(w.spawn(cx, async move |cx| {
                                let mut ms = 420;
                                loop {
                                    cx.background_executor().timer(std::time::Duration::from_millis(ms)).await;
                                    if cx.update(|w, cx| apply(&token, &target, step, w, cx)).is_err() {
                                        break;
                                    }
                                    ms = 85;
                                }
                            })));
                        }
                    }
                }
                w.refresh();
            });
        crate::motion::hover_bg(("pad-hover", id), button, fill, if s == "✓" { fill } else { hot })
    };
    let line = || div().flex().flex_none().gap(px(GAP));
    let header =
        line().child(key("✕", 38, String::new(), KEY_SIZE)).child(field).child(key("⌫", 37, "⌫".into(), KEY_SIZE));
    let shortcuts: &[&str] = match target.kind {
        Kind::Length => &["mm", "in", "…"],
        Kind::Angle => &["deg", "rad"],
        Kind::Count => &[],
    };
    let tabs = line()
        .children(["123", "fx", "𝑥"].iter().enumerate().map(|(i, k)| key(k, i, k.to_string(), KEY_SIZE)))
        .children(shortcuts.iter().enumerate().map(|(i, k)| key(k, 3 + i, k.to_string(), KEY_SIZE)));
    let draft = target.scratch.is_some();
    let mut pad = solid_card(t)
        .id("number-pad")
        .debug_selector(|| "number-pad".into())
        .when(!draft, |pad| {
            pad.on_mouse_down_out(|_, w, _| {
                close();
                w.refresh();
            })
        })
        .absolute()
        .top(pos.y)
        .left(pos.x)
        .w(px(pad_width))
        .h(px(pad_height))
        .px(px(S_2))
        .py(px(edge))
        .gap(px(GAP))
        .bg(t.float_bg_solid.mix(0.92, t.raised))
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        });
    let mut main = div().flex().flex_col().gap(px(GAP)).flex_1().min_h_0().child(header);
    if side {
        pad = pad.flex_row().child(tabs.flex_col());
    } else {
        main = main.child(tabs);
    }
    let mut body =
        div().id(("number-pad-body", PAGE.get())).flex().flex_col().gap(px(GAP)).flex_1().min_h_0().overflow_y_scroll();
    let mut last = line();
    if PAGE.get() == FRACTIONS {
        let part = PART.get();
        let number = text(t, FS_18)
            .w(px(span(2)))
            .h(px(KEY_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .font_weight(W_SEMIBOLD)
            .text_color(t.accent_hot)
            .child(div().truncate().child(part.numerator.to_string()));
        let mut controls = line().child(key("smaller", 40, "−".into(), KEY_SIZE)).child(number).child(key(
            "larger",
            42,
            "+".into(),
            KEY_SIZE,
        ));
        if part.whole.is_some() {
            controls = controls.child(key("mixed", 43, crate::i18n::t("prefs.pad.mixed"), span(2)));
        } else {
            controls = controls.child(key("/custom", 43, format!("{}/…", part.numerator), span(2)));
        }
        body = body.child(controls);
        let width = (span(6) - 3. * GAP) / 4.;
        let den = |i: usize| key(&format!("/{}", DENOMINATORS[i]), 44 + i, part.value(DENOMINATORS[i]), width);
        body = body.child(line().children((0..4).map(den))).child(line().children((4..8).map(den)));
        last = last.child(den(8));
    } else if PAGE.get() == 3 {
        for (row, group) in LENGTHS.chunks(3).enumerate() {
            body = body.child(
                line()
                    .children(group.iter().enumerate().map(|(i, k)| key(k, 30 + row * 3 + i, k.to_string(), span(2)))),
            );
        }
    } else if PAGE.get() == 2 {
        let known = inspector::expr::known();
        let values = known.values();
        if values.is_empty() {
            body =
                body.child(text(t, 12.).px(px(S_2)).text_color(t.text_mute).child(crate::i18n::t("prefs.pad.empty")));
        }
        for (i, (name, n)) in values.iter().enumerate() {
            body = body.child(key(
                name,
                100 + i,
                format!("{name}   {n} {}", known.unit(name).unwrap_or_default()),
                span(6),
            ));
        }
    } else {
        let mut keys = if PAGE.get() == 1 { FUNCTIONS } else { DIGITS };
        if PAGE.get() == 0 && target.kind == Kind::Length && Fraction::start(&raw, &mut selection).is_some() {
            keys[20] = "½";
        }
        if PAGE.get() == 0 && crate::i18n::decimal_mark() == ',' {
            keys[19] = ",";
        }
        if PAGE.get() == 1 && crate::i18n::decimal_mark() == ',' {
            keys[15] = ";";
        }
        for (r, chunk) in keys.chunks(6).enumerate() {
            let row = chunk.iter().enumerate().map(|(c, k)| key(k, 6 + r * 6 + c, k.to_string(), KEY_SIZE));
            if r < 3 {
                body = body.child(line().children(row));
            } else {
                last = last.children(row);
            }
        }
    }
    let ok = key("✓", 39, crate::i18n::t("common.ok"), span(2));
    main = main.child(body).child(last.child(div().ml_auto().child(ok)));
    // A scratch value is only copied to the tool on confirmation. Block presses behind
    // the pad so tapping the model cannot commit the previous value.
    let layer = div()
        .absolute()
        .inset_0()
        .when(draft, |d| {
            d.occlude().on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
        })
        .child(pad.child(main).child(drag))
        .child(
            canvas(
                |_, _, _| (),
                |_, _, w, _| {
                    w.on_mouse_event(|_: &MouseUpEvent, phase, _, _| {
                        if phase == DispatchPhase::Capture {
                            release()
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        );
    Some(deferred(layer).with_priority(crate::ui::tokens::Z_MODAL + 2).into_any_element())
}

pub(super) fn moved(ev: &MouseMoveEvent, w: &mut Window) {
    let Some(mut drag) = DRAG.get() else { return };
    if ev.pressed_button != Some(MouseButton::Left) {
        DRAG.set(None);
        return;
    }
    drag.live |= (ev.position - drag.from).magnitude() > f64::from(SLOP);
    DRAG.set(Some(drag));
    if drag.live {
        POSITION.set(Some(ev.position - drag.offset));
        w.refresh();
    }
}

pub(crate) fn kind(unit: &str) -> Kind {
    match unit {
        "mm" | "in" | "cm" | "m" | "ft" | "µm" | "thou" => Kind::Length,
        "°" | "deg" | "rad" => Kind::Angle,
        _ => Kind::Count,
    }
}
