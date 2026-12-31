//! The path tracer's values on the Camera tab, one set for the view and one for a saved picture.

#[cfg(test)]
#[path = "tracer_panel_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use fundacad_tracer::{denoise::active_for, Denoiser, Engine, Guides};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::super::view_controls::widgets;
use super::{chip, chips, hint, section as rows_under, tipped_row, LINE_H, ROW_GAP, SECTION_GAP};
use crate::i18n::{t as t_, tr};
use crate::motion::hover_bg;
use crate::theme::{
    ActiveTheme as _, Rgb, Theme, DOCK_LABEL_W, FLOAT_CHIP_RADIUS, FS_SMALL, R_PILL, S_1, S_2, S_3, S_6, S_7, W_MEDIUM,
    W_SEMIBOLD,
};
use crate::ui::reach::{self, reached, Row};
use crate::ui::{compact, field::Kind, icon, text, tooltip, Button, Choice, Control as _, Field, Segmented, Select};
use crate::viewport::trace::limits::{self, Limit, Limits, Side};
use crate::viewport::trace::prefs::Denoise;
use crate::viewport::trace::worker::worker;

/// Room for `65536` and `0.0001`.
const FIELD_W: f32 = S_7 * 2.;
/// The dot beside a value that is not the default, in the pane's own padding.
const DOT: f32 = S_1;
/// How far a pressable row and the dot reach into that padding.
const OUT: f32 = -S_2;
/// The section's place in the Camera tab, after Saved views, Lens, Depth of field and Picture.
const SECTION: usize = 4;
const RESOLUTIONS: [f32; 4] = [0., 0.5, 0.75, 1.];

struct Typed {
    side: Side,
    limit: Limit,
    input: Entity<InputState>,
    _events: Subscription,
}

pub struct Panel {
    pub side: Side,
    advanced: bool,
    /// Opened by its command, so it shows while the view is not path traced too.
    pub asked: bool,
    /// The quality each side had before its denoise was turned off, the view's first.
    kept: [Option<Denoise>; 2],
    fields: Vec<Typed>,
    focused: Option<(Side, Limit)>,
    /// The section's first control takes the keyboard once it is drawn.
    enter: Cell<bool>,
    pub scroll: ScrollHandle,
}

impl Global for Panel {}

fn panel(cx: &mut App) -> &mut Panel {
    if !cx.has_global::<Panel>() {
        cx.set_global(Panel {
            side: Side::View,
            advanced: false,
            asked: false,
            kept: [None; 2],
            fields: Vec::new(),
            focused: None,
            enter: Cell::new(false),
            scroll: ScrollHandle::new(),
        });
    }
    cx.global_mut::<Panel>()
}

pub fn asked(cx: &App) -> bool {
    cx.try_global::<Panel>().is_some_and(|p| p.asked)
}

pub fn set_asked(on: bool, cx: &mut App) {
    if on || asked(cx) {
        panel(cx).asked = on;
    }
}

/// What the fields of `side` stand for, top to bottom. A value that would change nothing has none.
pub fn number_rows(side: Side, l: &Limits, advanced: bool) -> Vec<Limit> {
    let mut out = vec![Limit::SampleCap];
    if l.noise_on {
        out.extend([Limit::Noise, Limit::FewestSamples]);
    }
    out.push(Limit::Time);
    if l.denoise != Denoise::Off {
        out.push(Limit::DenoiseStrength);
        if side == Side::View {
            out.push(Limit::DenoiseStart);
        }
    }
    if advanced {
        out.extend([
            Limit::Bounces,
            Limit::DiffuseBounces,
            Limit::GlossyBounces,
            Limit::TransmissionBounces,
            Limit::FireflyDirect,
            Limit::Firefly,
            Limit::RouletteStart,
        ]);
        if !l.new_seed || side == Side::View {
            out.push(Limit::Seed);
        }
    }
    out
}

/// The denoisers on offer: Open Image Denoise only once installed, or while it is the one picked.
pub fn engines(installed: bool, now: Engine) -> Vec<Engine> {
    [Engine::Auto, Engine::Funda, Engine::Filter, Engine::Oidn]
        .into_iter()
        .filter(|e| *e != Engine::Oidn || installed || now == Engine::Oidn)
        .collect()
}

fn engine_id(e: Engine) -> &'static str {
    match e {
        Engine::Auto => "auto",
        Engine::Filter => "filter",
        Engine::Oidn => "oidn",
        Engine::Funda => "funda",
    }
}

pub(super) fn words(k: Limit) -> (String, String) {
    let base = match k {
        Limit::Noise | Limit::FewestSamples | Limit::Time | Limit::DenoiseStart | Limit::Seed => {
            format!("render.tracer.{}", k.id())
        }
        _ => format!("prefs.experimental.{}", k.id()),
    };
    match k {
        Limit::Noise | Limit::FewestSamples | Limit::Time | Limit::DenoiseStart | Limit::Seed => {
            (t_(&base), t_(&format!("{base}.hint")))
        }
        _ => (t_(&format!("{base}.title")), t_(&format!("{base}.hint"))),
    }
}

fn at(side: Side) -> usize {
    usize::from(side == Side::Picture)
}

/// Makes the fields shown, they need a window, and keeps each in step with its stored value unless it is typed in.
pub(super) fn ensure(shown: bool, window: &mut Window, cx: &mut App) {
    if !shown {
        if let Some(p) = cx.has_global::<Panel>().then(|| panel(cx)) {
            p.focused = None;
            p.enter.set(false);
        }
        return;
    }
    let (side, advanced) = (panel(cx).side, panel(cx).advanced);
    let now = limits::current(side);
    let was = panel(cx).focused;
    let mut focused = None;
    for limit in number_rows(side, &now, advanced) {
        let have = panel(cx).fields.iter().find(|f| f.side == side && f.limit == limit).map(|f| f.input.clone());
        let input = have.unwrap_or_else(|| {
            let input = cx.new(|cx| InputState::new(window, cx));
            let events = window.subscribe(&input, cx, move |input, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    limits::commit(side, limit, &input.read(cx).value());
                    show_stored(side, limit, &input, window, cx);
                    cx.refresh_windows();
                }
            });
            panel(cx).fields.push(Typed { side, limit, input: input.clone(), _events: events });
            input
        });
        if input.focus_handle(cx).is_focused(window) {
            focused = Some((side, limit));
        } else {
            // The field's Blur event comes after this draw, too late for a value the stored one replaced.
            if was == Some((side, limit)) {
                limits::commit(side, limit, &input.read(cx).value());
            }
            show_stored(side, limit, &input, window, cx);
        }
    }
    panel(cx).focused = focused;
}

fn show_stored(side: Side, limit: Limit, input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let text = limit.text(&limits::current(side));
    if input.read(cx).value() != text.as_str() {
        input.update(cx, |s, cx| s.set_value(text, window, cx));
    }
}

/// The focus stayed on a part that is not drawn any more, where no key reaches the shell's bindings.
pub(super) fn focus_lost(shown: bool, window: &Window, cx: &App) -> bool {
    let Some(p) = cx.try_global::<Panel>() else { return false };
    let drawn = |f: &Typed| shown && p.focused == Some((f.side, f.limit));
    p.fields.iter().any(|f| f.input.focus_handle(cx).is_focused(window) && !drawn(f))
}

/// Puts the section at the top of the tab and the keyboard on its first control, once both are drawn.
pub(super) fn reveal(cx: &mut App) {
    panel(cx).scroll.scroll_to_top_of_item(SECTION);
    enter(cx);
}

/// The Camera tab's pane with the scroll [`reveal`] moves.
pub(super) fn scrolled(pane: Stateful<Div>, cx: &App) -> Stateful<Div> {
    match cx.try_global::<Panel>() {
        Some(p) => pane.track_scroll(&p.scroll),
        None => pane,
    }
}

/// A tab left and opened again starts at its top, which a tracked scroll does not do by itself.
pub(super) fn to_top(cx: &mut App) {
    if cx.has_global::<Panel>() {
        panel(cx).scroll = ScrollHandle::new();
    }
}

pub(super) fn enter(cx: &mut App) {
    panel(cx).enter.set(true);
    cx.refresh_windows();
}

/// Esc in a field puts the stored value back and leaves it, true when it was one.
pub(super) fn escape(ks: &Keystroke, shell: &FocusHandle, window: &mut Window, cx: &mut App) -> bool {
    if ks.key != "escape" || ks.modifiers.modified() {
        return false;
    }
    let held = cx.try_global::<Panel>().and_then(|p| {
        let f = p.fields.iter().find(|f| f.input.focus_handle(cx).is_focused(window))?;
        Some((f.side, f.limit, f.input.clone()))
    });
    let Some((side, limit, input)) = held else { return false };
    show_stored(side, limit, &input, window, cx);
    window.focus(shell, cx);
    true
}

fn change(side: Side, cx: &mut App, f: impl FnOnce(&mut Limits)) {
    limits::edit(side, f);
    cx.refresh_windows();
}

/// A row of the panel, a dot in the margin while it is not at its default, level with the row's first line.
fn part(t: &Theme, name: &'static str, differs: bool, line: DefiniteLength, el: impl IntoElement) -> AnyElement {
    div()
        .relative()
        .debug_selector(move || format!("rd-tracer-row-{name}"))
        .child(el)
        .when(differs, |d| {
            d.child(
                div().absolute().left(px(OUT)).top_0().h(line).flex().items_center().child(
                    div()
                        .debug_selector(move || format!("rd-tracer-dot-{name}"))
                        .size(px(DOT))
                        .rounded(px(R_PILL))
                        .bg(t.accent),
                ),
            )
        })
        .into_any_element()
}

fn label(t: &Theme, name: &'static str, words: String, tip: String) -> Stateful<Div> {
    let id = SharedString::from(format!("rd-tracer-label-{name}"));
    let named = id.to_string();
    text(t, FS_SMALL)
        .id(id)
        .debug_selector(move || named)
        .text_color(t.text_dim)
        .tooltip(tooltip::text(tip))
        .child(words)
}

/// A label level with the middle of a control taller than a chip.
fn level(label: Stateful<Div>, control: impl IntoElement) -> Div {
    div().flex().items_center().gap(px(S_2)).child(label).child(control)
}

fn default_line(now: String) -> String {
    tr!("prefs.experimental.default", value = now)
}

struct Rows<'a> {
    t: &'a Theme,
    cx: &'a App,
    side: Side,
    now: Limits,
    default: Limits,
}

impl Rows<'_> {
    fn number(&self, k: Limit) -> AnyElement {
        let (t, name) = (self.t, k.id());
        let (words, tip) = words(k);
        let p = self.cx.try_global::<Panel>();
        let input = p.and_then(|p| p.fields.iter().find(|f| f.side == self.side && f.limit == k));
        let id = SharedString::from(format!("rd-tracer-{name}"));
        let mut field = Field::new(id).kind(Kind::Param).value(k.text(&self.now));
        if let Some(f) = input {
            field = field.input(f.input.clone());
        }
        let tip = format!("{tip} {}", default_line(k.text(&self.default)));
        let label = label(t, name, words, tip).flex_1().min_w_0();
        let row = level(label, div().flex().flex_none().w(px(FIELD_W)).child(field));
        part(t, name, k.get(&self.now) != k.get(&self.default), relative(1.), row)
    }

    fn switch(
        &self,
        name: &'static str,
        words: String,
        on: bool,
        default: bool,
        set: fn(&mut Limits, bool),
    ) -> AnyElement {
        let side = self.side;
        let id = SharedString::from(format!("rd-tracer-{name}"));
        let el = widgets::toggle(self.t, &id, words, on, true)
            .mx(px(OUT))
            .debug_selector(move || format!("rd-tracer-{name}"))
            .on_click(move |_, _, cx| change(side, cx, |l| set(l, !on)));
        part(self.t, name, on != default, relative(1.), reached(id, el).inset())
    }

    /// A label beside chips, one of which is lit.
    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        name: &'static str,
        (words, tip): (String, String),
        items: Vec<(T, String)>,
        (now, default): (T, T),
        set: fn(&mut Limits, T),
    ) -> AnyElement {
        let (t, side) = (self.t, self.side);
        let (values, labels): (Vec<T>, Vec<String>) = items.into_iter().unzip();
        let row = ChipRow {
            name,
            labels,
            chosen: values.iter().position(|v| *v == now),
            pick: Rc::new(move |i, cx| change(side, cx, |l| set(l, values[i]))),
        };
        part(t, name, now != default, px(compact::press(LINE_H)).into(), tipped_row(t, words, Some(tip), row, None))
    }

    fn sampling(&self) -> Vec<AnyElement> {
        let mut out = vec![self.number(Limit::SampleCap)];
        out.push(self.switch(
            "noiseOn",
            t_("render.tracer.noise"),
            self.now.noise_on,
            self.default.noise_on,
            |l, on| l.noise_on = on,
        ));
        if self.now.noise_on {
            out.push(hint(self.t, t_("render.tracer.noise.hint")).into_any_element());
            out.extend([self.number(Limit::Noise), self.number(Limit::FewestSamples)]);
        }
        out.push(self.number(Limit::Time));
        out
    }

    fn denoise(&self) -> Vec<AnyElement> {
        let (t, side, now, default) = (self.t, self.side, self.now, self.default);
        let on = now.denoise != Denoise::Off;
        let toggle = widgets::toggle(t, "rd-tracer-denoiseOn", t_("render.denoise.title"), on, true)
            .mx(px(OUT))
            .debug_selector(|| "rd-tracer-denoiseOn".into())
            .on_click(move |_, _, cx| {
                let kept = &mut panel(cx).kept[at(side)];
                let next = match limits::current(side).denoise {
                    Denoise::Off => kept.take().unwrap_or(side.defaults().denoise),
                    was => {
                        *kept = Some(was);
                        Denoise::Off
                    }
                };
                change(side, cx, |l| l.denoise = next);
            });
        let differs = on != (default.denoise != Denoise::Off);
        let toggle = reached("rd-tracer-denoiseOn", toggle).inset();
        let mut out = vec![part(t, "denoiseOn", differs, relative(1.), toggle)];
        if !on {
            return out;
        }
        let engines = engines(fundacad_tracer::oidn::api().is_some(), now.denoiser);
        let options = engines
            .iter()
            .map(|e| Choice::new(engine_id(*e), t_(&format!("prefs.experimental.denoiser.{}", engine_id(*e)))))
            .collect();
        let select = Select::new("rd-tracer-denoiser", options, engine_id(now.denoiser)).on_change(move |v, _, cx| {
            if let Some(e) = engines.iter().find(|e| engine_id(**e) == v.as_ref()) {
                change(side, cx, |l| l.denoiser = *e);
            }
        });
        let tip = t_("prefs.experimental.denoiser.hint");
        let label = label(t, "denoiser", t_("prefs.experimental.denoiser.title"), tip).flex_none().w(px(DOCK_LABEL_W));
        let row = level(label, div().flex_1().min_w_0().child(select));
        out.push(part(t, "denoiser", now.denoiser != default.denoiser, relative(1.), row));
        if active_for(now.denoiser) != Denoiser::Filter {
            out.push(self.choice(
                "quality",
                (t_("render.tracer.quality"), t_("render.tracer.quality.hint")),
                [Denoise::Standard, Denoise::High].map(|q| (q, t_(q.key()))).to_vec(),
                (now.denoise, default.denoise),
                |l, q| l.denoise = q,
            ));
        }
        out.push(self.choice(
            "guides",
            (t_("render.tracer.guides"), t_("render.tracer.guides.hint")),
            vec![
                (Guides::None, t_("render.tracer.guides.none")),
                (Guides::Color, t_("render.tracer.guides.color")),
                (Guides::ColorNormal, t_("render.tracer.guides.colorNormal")),
            ],
            (now.guides, default.guides),
            |l, g| l.guides = g,
        ));
        out.push(self.number(Limit::DenoiseStrength));
        if side == Side::View {
            out.push(self.number(Limit::DenoiseStart));
        }
        out
    }

    fn advanced(&self, open: bool) -> Vec<AnyElement> {
        let (now, default) = (self.now, self.default);
        let mut out = vec![advanced_head(self.t, open)];
        if !open {
            return out;
        }
        if self.side == Side::View {
            let percent = |k: f32| match k {
                0. => t_("prefs.experimental.auto"),
                k => format!("{}%", (k * 100.).round()),
            };
            let mut scales = RESOLUTIONS.to_vec();
            // One typed into an older version.
            if !scales.contains(&now.trace_scale) {
                scales.push(now.trace_scale);
            }
            out.push(self.choice(
                "traceScale",
                (t_("render.tracer.resolution"), t_("render.tracer.resolution.hint")),
                scales.into_iter().map(|k| (k, percent(k))).collect(),
                (now.trace_scale, default.trace_scale),
                |l, k| l.trace_scale = k,
            ));
        }
        out.extend(
            [
                Limit::Bounces,
                Limit::DiffuseBounces,
                Limit::GlossyBounces,
                Limit::TransmissionBounces,
                Limit::FireflyDirect,
                Limit::Firefly,
                Limit::RouletteStart,
            ]
            .map(|k| self.number(k)),
        );
        if self.side == Side::Picture {
            out.push(self.switch("newSeed", t_("render.tracer.newSeed"), now.new_seed, default.new_seed, |l, on| {
                l.new_seed = on
            }));
        }
        if self.side == Side::View || !now.new_seed {
            out.push(self.number(Limit::Seed));
        }
        // The software adapter only has the random numbers.
        if !worker().status().cpu {
            out.push(self.choice(
                "pattern",
                (t_("render.tracer.pattern"), t_("render.tracer.pattern.hint")),
                vec![(false, t_("render.tracer.pattern.blue")), (true, t_("render.tracer.pattern.random"))],
                (now.random_pattern, default.random_pattern),
                |l, r| l.random_pattern = r,
            ));
        }
        out
    }

    fn foot(&self) -> AnyElement {
        let side = self.side;
        let from = match side {
            Side::View => "render.tracer.copyPicture",
            Side::Picture => "render.tracer.copyView",
        };
        let copy = Button::new("rd-tracer-copy", t_(from))
            .icon("copy")
            .disabled(limits::copied(side) == self.now)
            .on_click(move |_, _, cx| {
                limits::copy_to(side);
                cx.refresh_windows();
            });
        let reset = Button::new("rd-tracer-reset", t_("prefs.experimental.resetAction"))
            .icon("undo")
            .disabled(!limits::changed(side))
            .on_click(move |_, _, cx| {
                limits::reset(side);
                cx.refresh_windows();
            });
        div()
            .debug_selector(|| "rd-section-tracer-foot".into())
            .flex()
            .flex_wrap()
            .gap(px(S_2))
            .child(copy)
            .child(reset)
            .into_any_element()
    }
}

type Pick = Rc<dyn Fn(usize, &mut App)>;

/// The chips of a [`Rows::choice`], one Tab stop with the arrows inside it.
#[derive(IntoElement)]
struct ChipRow {
    name: &'static str,
    labels: Vec<String>,
    chosen: Option<usize>,
    pick: Pick,
}

impl RenderOnce for ChipRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let ChipRow { name, labels, chosen, pick } = self;
        let disabled = vec![false; labels.len()];
        let id = ElementId::Name(format!("rd-tracer-{name}").into());
        let row = Row::new(&id, chosen, &disabled, false, window, cx);
        let items = labels.into_iter().enumerate().map(|(i, words)| {
            let id = SharedString::from(format!("rd-tracer-{name}-{i}"));
            let (named, pick) = (id.to_string(), pick.clone());
            let el = chip(&t, id.clone(), words, chosen == Some(i), true)
                .debug_selector(move || named)
                .on_click(move |_, _, cx| pick(i, cx));
            reached(id, el).part(Row::part(row.as_ref(), i))
        });
        let el = chips(items.collect::<Vec<_>>());
        match row {
            Some(row) => row.keys(el, disabled, move |i, _, cx| pick(i, cx)),
            None => el,
        }
    }
}

fn advanced_head(t: &Theme, open: bool) -> AnyElement {
    let el = text(t, FS_SMALL)
        .id("rd-tracer-advanced")
        .debug_selector(|| "rd-tracer-advanced".into())
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_h(px(t.hit(S_6)))
        .mx(px(OUT))
        .px(px(S_2))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .font_weight(if open { W_SEMIBOLD } else { W_MEDIUM })
        .cursor_pointer()
        .child(icon(if open { "caretDown" } else { "caretRight" }, S_3, t.text_dim))
        .child(t_("render.mat.advanced"))
        .on_click(|_, _, cx| {
            let p = panel(cx);
            p.advanced = !p.advanced;
            cx.refresh_windows();
        });
    let el = hover_bg("rd-tracer-advanced-bg", el, Rgb::TRANSPARENT, t.hover_wash);
    reached("rd-tracer-advanced", el).inset().into_any_element()
}

fn side_switch(side: Side, enter: bool) -> Segmented {
    let value = if side == Side::View { "view" } else { "picture" };
    Segmented::new("rd-tracer-side", value)
        .option("view", t_("render.tracer.view"))
        .icon_last("view-pathtraced")
        .option("picture", t_("render.camera.picture"))
        .icon_last("camera")
        .full_width()
        .claim(enter)
        .on_change(|v, _, cx| {
            panel(cx).side = if v.as_ref() == "view" { Side::View } else { Side::Picture };
            cx.refresh_windows();
        })
}

/// The Path tracer section.
pub(super) fn section(t: &Theme, cx: &App) -> AnyElement {
    let body = div().debug_selector(|| "rd-tracer".into()).flex().flex_col().gap(px(SECTION_GAP));
    let heading = "render.tracer.heading";
    if crate::safe_mode::active().is_some() {
        let locked = hint(t, t_("prefs.experimental.locked")).into_any_element();
        return body.child(rows_under(t, heading, vec![locked])).into_any_element();
    }
    let Some(p) = cx.try_global::<Panel>() else { return body.into_any_element() };
    let rows = Rows { t, cx, side: p.side, now: limits::current(p.side), default: p.side.defaults() };
    let mut key_context = KeyContext::default();
    key_context.add(crate::commands::TYPES_AHEAD);
    key_context.add(reach::OWNS_TAB);
    key_context.add(reach::OWNS_ESC);
    let body = body
        .key_context(key_context)
        .on_key_down(|e, window, cx| {
            if reach::leave(e, window, cx) {
                cx.stop_propagation();
            } else if let Some(back) = reach::tab(e) {
                cx.stop_propagation();
                reach::step(None, back, window, cx);
            }
        })
        .child(rows_under(t, heading, vec![side_switch(p.side, p.enter.take()).into_any_element()]))
        .child(rows_under(t, "render.tracer.sampling", rows.sampling()))
        .child(rows_under(t, "render.denoise.title", rows.denoise()))
        .child(
            div()
                .debug_selector(|| "rd-section-tracer-advanced".into())
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(rows.advanced(p.advanced)),
        )
        .child(rows.foot());
    reach::section(reach::pane(&p.scroll, body)).into_any_element()
}
