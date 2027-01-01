//! The view controls column at the stage's right edge, FundaCAD 1's ViewportControls.vue: snapping, grid and
//! units, views and projection, the three view modes, and the Display popover with shading, overlays, X-ray and
//! wireframe.

pub mod capture;
#[cfg(test)]
#[path = "capture_tests.rs"]
mod capture_tests;
#[cfg(test)]
mod retry_tests;
pub(super) mod screenshot;
#[cfg(test)]
#[path = "popover_tests.rs"]
mod tests;
pub mod units;
pub(super) mod versions;
pub(super) mod widgets;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::*;

use super::render_dock::{slider, slider_frac, slider_value};
use super::sheets::{Sheet, Sheets};
use super::Shell;
use crate::commands::{self, register, Group};
use crate::i18n::{tr, Label};
use crate::motion::{self, mix};
use crate::selection::Filter;
use crate::theme::{
    inner_radius, Rgb, Theme, FLOAT_CHIP_RADIUS, FLOAT_GAP, FLOAT_RADIUS, FS_MICRO, FS_SMALL, MONO_FONT, S_1, S_2,
    W_SEMIBOLD,
};
use crate::ui::controls::Segmented;
use crate::ui::tokens::{BORDER, GROUP_PAD};
use crate::ui::{compact, float_group, icon, text};
use crate::viewport::inspecting::Card;
use crate::viewport::{Display, Matcap, OverlayKind, Projection, StripeDirection, Stripes, ViewMode, Viewport};
use units::Unit;
use widgets::{choice, note, popover, rule, section, swatch, toggle, wide};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pop {
    Snap,
    Grid,
    Views,
    Display,
    Screenshot,
    Versions,
}

impl Pop {
    fn key(self) -> &'static str {
        match self {
            Pop::Snap => "snap",
            Pop::Grid => "grid",
            Pop::Views => "views",
            Pop::Display => "display",
            Pop::Screenshot => "screenshot",
            Pop::Versions => "versions",
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct State {
    open: Option<Pop>,
    appearance: bool,
    /// The popover a press outside just closed: the click that follows on its own button must not open it again.
    closed: Option<(Pop, Instant)>,
    pub(super) history_hidden: bool,
    pub(super) items_hidden: bool,
    /// In a stage too narrow for both cards, the one open there and whether that was in a sketch. What was left open
    /// in a wide one stays as it is.
    drawer: Option<(Option<Sheet>, bool)>,
    saving: std::rc::Rc<std::cell::Cell<bool>>,
    shot: screenshot::State,
    versions: versions::State,
    pub(super) sheets: Sheets,
}

const ITEMS_KEY: &str = "shell.items";
const HISTORY_KEY: &str = "shell.history";

impl State {
    /// The Items and History cards as they were left, open the first time.
    pub(super) fn restored() -> Self {
        let hidden = |key| !crate::settings::read(key).unwrap_or(true);
        Self { items_hidden: hidden(ITEMS_KEY), history_hidden: hidden(HISTORY_KEY), ..Self::default() }
    }

    pub(super) fn items_shown(&self) -> bool {
        if compact::on() {
            return self.sheets.open == Some(Sheet::Items);
        }
        if let Some((open, _)) = self.drawer {
            return open == Some(Sheet::Items);
        }
        !self.items_hidden
    }

    pub(super) fn history_shown(&self) -> bool {
        if compact::on() {
            return self.sheets.open == Some(Sheet::Side);
        }
        if let Some((open, _)) = self.drawer {
            return open == Some(Sheet::Side);
        }
        !self.history_hidden
    }

    pub(super) fn show_items(&mut self) {
        if compact::on() {
            self.sheets.open = Some(Sheet::Items);
        } else if let Some((open, _)) = &mut self.drawer {
            *open = Some(Sheet::Items);
        } else {
            self.items_hidden = false;
        }
    }

    /// True where one card at a time is open and the choice is not kept.
    fn flip(&mut self, sheet: Sheet) -> bool {
        let open = match &mut self.drawer {
            _ if compact::on() => &mut self.sheets.open,
            Some((open, _)) => open,
            None => return false,
        };
        *open = (*open != Some(sheet)).then_some(sheet);
        true
    }

    /// Items and History open one at a time while `narrow`. Both start closed there, and again as a sketch begins or
    /// ends, as an open card would hide what it brings.
    pub(super) fn fold(&mut self, narrow: bool, sketch: bool) {
        if !narrow {
            self.drawer = None;
        } else if self.drawer.is_none_or(|(_, was)| was != sketch) {
            self.drawer = Some((None, sketch));
        }
    }

    pub(super) fn toggle_items(&mut self) {
        if self.flip(Sheet::Items) {
            return;
        }
        self.items_hidden = !self.items_hidden;
        crate::settings::write(ITEMS_KEY, &!self.items_hidden);
    }

    pub(super) fn toggle_history(&mut self) {
        if self.flip(Sheet::Side) {
            return;
        }
        self.history_hidden = !self.history_hidden;
        crate::settings::write(HISTORY_KEY, &!self.history_hidden);
    }

    /// Whether the Items and the History card are left open, on a phone too, where they are sheets.
    pub(super) fn cards_shown(&self) -> (bool, bool) {
        (!self.items_hidden, !self.history_hidden)
    }

    pub(super) fn show_cards(&mut self, items: bool, history: bool) {
        (self.items_hidden, self.history_hidden) = (!items, !history);
        crate::settings::write(ITEMS_KEY, &items);
        crate::settings::write(HISTORY_KEY, &history);
    }

    /// What a click on `pop`'s button does to the open popover.
    pub(super) fn toggle(&mut self, pop: Pop, now: Instant) {
        let just_closed = self.closed.take().is_some_and(|(p, at)| p == pop && now - at < Duration::from_millis(400));
        self.open = if just_closed || self.open == Some(pop) { None } else { Some(pop) };
    }

    pub(super) fn close_outside(&mut self, now: Instant) {
        if let Some(p) = self.open.take() {
            self.closed = Some((p, now));
        }
    }

    pub(super) fn is_open(&self, pop: Pop) -> bool {
        self.open == Some(pop)
    }
}

const VIEWS: [&str; 6] = ["top", "bottom", "front", "back", "right", "left"];
const FILTERS: [(Filter, &str, Option<&str>); 3] = [
    (Filter::Auto, "viewControls.select.auto", Some("viewControls.select.autoHint")),
    (Filter::Faces, "viewControls.select.faces", None),
    (Filter::Bodies, "viewControls.select.bodies", None),
];

/// The view commands the column and its keys share.
pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    let edits: [(&'static str, &'static str, fn(&mut Display)); 9] = [
        ("persp", "command.persp", |d| d.projection = d.projection.next()),
        ("toggle-xray", "viewControls.display.xray", |d| d.xray = !d.xray),
        ("viewmode-matcap", "command.viewmodeMatcap", |d| d.pick(ViewMode::Matcap)),
        ("viewmode-realtime", "command.viewmodeRealtime", |d| d.pick(ViewMode::Realtime)),
        ("viewmode-pathtraced", "command.viewmodePathtraced", |d| d.pick(ViewMode::Pathtraced.chosen())),
        ("toggle-wireframe", "viewControls.display.wireframe", |d| d.wireframe = !d.wireframe),
        ("clean-view", "viewControls.overlays.clean", |d| d.overlays.on = !d.overlays.on),
        ("viewmode-cycle", "command.viewmodeCycle", |d| d.pick(d.view_mode.cycle(false))),
        ("viewmode-cycle-back", "shortcuts.action.viewmodeBack", |d| d.pick(d.view_mode.cycle(true))),
    ];
    for (id, label, edit) in edits {
        let v = viewport.clone();
        register(cx, id, Label::Key(label), Group::View, move |_, cx| v.update(cx, |v, cx| edit_display(v, edit, cx)));
    }
    let analyses: [(&'static str, &'static str, &'static str, fn(&mut Display)); 3] = [
        ("zebra", "viewControls.analysis.zebra", "analysis.zebra.needBody", |d| d.zebra = !d.zebra),
        ("curvature", "viewControls.analysis.curvature", "analysis.curvature.needBody", |d| d.combs = !d.combs),
        ("component-colors", "viewControls.analysis.colors", "analysis.colors.needBody", |d| {
            d.body_colors = !d.body_colors
        }),
    ];
    for (id, label, need_body, edit) in analyses {
        let v = viewport.clone();
        register(cx, id, Label::Key(label), Group::View, move |_, cx| {
            if v.read(cx).body_count() == 0 {
                return crate::overlay::toast(cx, crate::overlay::Toast::info(tr!(need_body)));
            }
            v.update(cx, |v, cx| {
                edit_display(v, edit, cx);
                // FundaCAD 1's face colour analyses take turns: body colours leave the overhang one.
                if v.display().body_colors && matches!(v.inspecting().card, Some(Card::Overhang | Card::Draft)) {
                    v.open_card(None, cx);
                }
            })
        });
    }
    let v = viewport.clone();
    register(cx, "toggle-reference-images", Label::Key("refImage.toggleAll"), Group::View, move |_, cx| {
        v.update(cx, |v, cx| {
            edit_display(v, |d| d.overlays.set(OverlayKind::References, !d.overlays.kind(OverlayKind::References)), cx)
        })
    });
}

/// Commands for the popovers worth finding by name.
pub(super) fn install_options(shell: WeakEntity<Shell>, cx: &mut App) {
    let pops = [
        ("screenshot-options", "viewControls.screenshot.options", Pop::Screenshot),
        ("versions", "versions.title", Pop::Versions),
    ];
    for (id, label, pop) in pops {
        let shell = shell.clone();
        register(cx, id, Label::Key(label), Group::View, move |_, cx| {
            let _ = shell.update(cx, |s, cx| {
                s.view_ctl.toggle(pop, Instant::now());
                cx.notify();
            });
        });
    }
}

#[cfg(feature = "shot")]
/// A shot run's `display-popover` step opens the Display popover, the shot steps have no click.
pub(super) fn install_shot(shell: WeakEntity<Shell>, cx: &mut App) {
    register(cx, "display-popover", Label::Key("viewControls.display.title"), Group::View, move |_, cx| {
        let _ = shell.update(cx, |s, cx| {
            s.view_ctl.toggle(Pop::Display, Instant::now());
            cx.notify();
        });
    });
}

fn edit_display(v: &mut Viewport, f: impl FnOnce(&mut Display), cx: &mut Context<Viewport>) {
    let mut d = v.display().clone();
    f(&mut d);
    v.set_display(d, cx);
}

impl Shell {
    fn display(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Display)) {
        self.viewport.update(cx, |v, cx| edit_display(v, f, cx));
    }

    fn choose_mode(&mut self, m: ViewMode, cx: &mut Context<Self>) {
        self.display(cx, |d| d.pick(m.chosen()));
        cx.notify();
    }

    fn pop_button(
        &self,
        t: &Theme,
        pop: Pop,
        glyph: &'static str,
        tip: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let lit = self.view_ctl.is_open(pop) || (pop == Pop::Display && self.lit_display(cx));
        column_button(t, glyph, tip, lit).on_click(cx.listener(move |this, _, _, cx| {
            this.view_ctl.toggle(pop, Instant::now());
            cx.notify();
        }))
    }

    fn lit_display(&self, cx: &App) -> bool {
        let d = self.viewport.read(cx).display();
        d.xray || d.wireframe
    }

    fn close_pop(e: Entity<Self>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        move |_, _, cx| {
            e.update(cx, |s, cx| {
                s.view_ctl.close_outside(Instant::now());
                cx.notify();
            })
        }
    }

    /// The curvature combs, drawn over the stage through the camera.
    pub(super) fn combs_layer(&self, cx: &App) -> Option<Canvas<()>> {
        let vp = self.viewport.read(cx);
        let lines = vp.combs();
        if lines.is_empty() {
            return None;
        }
        let cam = vp.camera().clone();
        let colour = Rgb::hex(crate::viewport::COMB_COLOR).alpha(0.9);
        Some(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let size = glam::Vec2::new(bounds.size.width / px(1.), bounds.size.height / px(1.));
                    let at = |v: glam::Vec2| point(bounds.origin.x + px(v.x), bounds.origin.y + px(v.y));
                    for [a, b] in &lines {
                        let (Some(a), Some(b)) = (cam.pixel(*a, size), cam.pixel(*b, size)) else { continue };
                        let mut path = PathBuilder::stroke(px(1.));
                        path.move_to(at(a));
                        path.line_to(at(b));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, Hsla::from(colour));
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }

    pub(super) fn view_controls(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        let room = window.viewport_size().height - px(S_2) * 2.;
        let vp = self.viewport.read(cx);
        let unit = units::unit();
        let grid_label = units::fmt_length(vp.grid_step_mm(), unit);
        let mode = vp.display().view_mode;

        let grid_open = self.view_ctl.is_open(Pop::Grid);
        let (raised, wash, dim, hot) = (t.raised, t.accent_wash, t.text_dim, t.accent_hot);
        let grid_el = div()
            .id("grid")
            .h(px(compact::press(32.)))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(inner_radius(FLOAT_RADIUS, GROUP_PAD + BORDER)))
            .squircle()
            .font_family(MONO_FONT)
            .text_size(px(FS_MICRO))
            .font_weight(W_SEMIBOLD)
            .cursor_pointer()
            .tooltip(crate::ui::tooltip::text(tr!("viewControls.grid.title")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.view_ctl.toggle(Pop::Grid, Instant::now());
                cx.notify();
            }))
            .child(grid_label.replace(' ', ""));
        let grid = motion::hover("grid-bg", grid_el, move |d, m| {
            d.bg(mix(mix(Rgb::TRANSPARENT, raised, m.hover * (1. - m.on)), wash, m.on)).text_color(mix(dim, hot, m.on))
        })
        .on(grid_open);

        let me = cx.entity();
        let anchored = |button: AnyElement, pop: Pop, body: Option<Vec<AnyElement>>| {
            div()
                .relative()
                .child(button)
                .children(body.map(|rows| popover(t, pop.key(), room, Self::close_pop(me.clone()), rows)))
        };
        let open = |p: Pop| self.view_ctl.is_open(p);
        let snap = anchored(
            self.pop_button(t, Pop::Snap, "magnet", tr!("viewControls.snap.title"), cx).into_any_element(),
            Pop::Snap,
            open(Pop::Snap).then(|| self.snap_rows(t, cx)),
        );
        let grid = anchored(grid.into_any_element(), Pop::Grid, open(Pop::Grid).then(|| self.grid_rows(t, unit, cx)));
        let views = anchored(
            self.pop_button(t, Pop::Views, "views", tr!("viewControls.views.title"), cx).into_any_element(),
            Pop::Views,
            open(Pop::Views).then(|| self.view_rows(t, cx)),
        );
        let display = anchored(
            self.pop_button(t, Pop::Display, "shaded", tr!("viewControls.display.title"), cx).into_any_element(),
            Pop::Display,
            open(Pop::Display).then(|| self.display_rows(t, cx)),
        );
        let shot = anchored(
            self.screenshot_button(t, cx).into_any_element(),
            Pop::Screenshot,
            open(Pop::Screenshot).then(|| self.screenshot_rows(t, window, cx)),
        );
        let versions = anchored(
            self.pop_button(t, Pop::Versions, "versions", tr!("viewControls.versions"), cx)
                .debug_selector(|| "vc-versions".into())
                .into_any_element(),
            Pop::Versions,
            open(Pop::Versions).then(|| self.version_rows(t, cx)),
        );
        let reset = column_button(t, "view-reset", format!("{} (Shift+Home)", tr!("viewControls.resetCamera")), false)
            .on_click(|_, window, cx| commands::run("reset-camera", window, cx));

        let paused = self.viewport.read(cx).trace_paused();
        let modes = ViewMode::ALL.map(|m| match m.block() {
            Some(why) if m.can_retry() => column_button(t, m.icon(), why, false)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_mode(m, cx))),
            Some(why) => blocked_button(t, m.icon(), SharedString::from(why)),
            None => column_button(t, m.icon(), mode_tip(m, paused.as_deref()), mode == m)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_mode(m, cx))),
        });
        let sketching = self.viewport.read(cx).sketching();
        let narrow = self.view_ctl.drawer.is_some();
        let history_on = self.view_ctl.history_shown();
        let history_tip = tr!(if sketching { "viewControls.sketchOptions" } else { "viewControls.history" });
        // The compact shell scrolls them all in one card.
        let phone = compact::on();
        let group = || if phone { div().flex().flex_col().gap(px(2.)) } else { float_group(t) };
        let line = || phone.then(|| div().flex_none().mx(px(S_2)).h(px(1.)).bg(t.line));
        let history = (!phone).then(|| {
            column_button(t, "history", history_tip, history_on).on_click(cx.listener(|this, _, _, cx| {
                this.view_ctl.toggle_history();
                cx.notify();
            }))
        });
        let items = column_button(t, "items", tr!("viewControls.items"), self.view_ctl.items_shown())
            .debug_selector(|| "switch-items".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.view_ctl.toggle_items();
                cx.notify();
            }));
        let (switches, history) = if narrow { (history, None) } else { (None, history) };
        div()
            .flex()
            .flex_col()
            .gap(px(if phone { S_1 } else { FLOAT_GAP }))
            .children(switches.map(|h| group().child(items).child(h)))
            .child(group().child(snap).child(grid).child(views).child(reset))
            .children(line())
            .child(group().children(modes))
            .children(line())
            .child(group().child(display).child(shot).child(versions).children(history))
            .children(line())
            .child(
                group().child(
                    column_button(t, "bug", tr!("viewControls.report"), false)
                        .on_click(|_, window, cx| commands::run("report-problem", window, cx)),
                ),
            )
    }

    fn snap_rows(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.viewport.read(cx).display().sketch;
        let flip = |id: &'static str, label: &'static str, on: bool, f: fn(&mut Display)| {
            toggle(t, id, tr!(label), on, true)
                .on_click(cx.listener(move |this, _, _, cx| this.display(cx, f)))
                .into_any_element()
        };
        vec![
            section(t, &tr!("viewControls.snap.to")),
            flip("snap-grid", "viewControls.grid", s.snap, |d| d.sketch.snap = !d.sketch.snap),
            rule(t),
            section(t, &tr!("viewControls.snap.show")),
            flip("show-grid", "viewControls.snap.sketchGrid", s.grid, |d| d.sketch.grid = !d.sketch.grid),
            flip("show-constraints", "viewControls.snap.constraints", s.constraints, |d| {
                d.sketch.constraints = !d.sketch.constraints
            }),
            flip("show-dimensions", "viewControls.snap.dimensions", s.dimensions, |d| {
                d.sketch.dimensions = !d.sketch.dimensions
            }),
        ]
    }

    fn grid_rows(&self, t: &Theme, unit: Unit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let step = units::fmt_length(self.viewport.read(cx).grid_step_mm(), unit);
        let mut rows = vec![section(t, &tr!("viewControls.grid.units"))];
        rows.extend(Unit::ALL.map(|u| {
            choice(t, u.id(), None, &u.label(), None, u == unit, true)
                .on_click(cx.listener(move |_, _, _, cx| crate::prefs::units::set(u, cx)))
                .into_any_element()
        }));
        rows.push(rule(t));
        rows.push(section(t, &tr!("viewControls.grid")));
        rows.push(note(t, tr!("viewControls.grid.note", step = step)));
        rows
    }

    fn view_rows(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let appearance = self.view_ctl.appearance;
        let tab = |id: &'static str, label: &'static str, to: bool| {
            widgets::tab(t, id, tr!(label), appearance == to).on_click(cx.listener(move |this, _, _, cx| {
                this.view_ctl.appearance = to;
                cx.notify();
            }))
        };
        let tabs_row = widgets::tab_bar(t)
            .child(tab("tab-views", "viewControls.views.title", false))
            .child(tab("tab-appearance", "viewControls.views.appearance", true))
            .into_any_element();
        let mut rows = vec![tabs_row];
        if !appearance {
            let run = |id: &'static str| {
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| commands::run(id, window, cx)
            };
            rows.push(
                wide(t, "view-default", Some("view-iso"), &tr!("viewControls.views.default"), false)
                    .on_click(run("iso"))
                    .into_any_element(),
            );
            rows.push(div().h(px(S_1)).into_any_element());
            rows.push(
                wide(t, "view-fit", Some("view-fit"), &tr!("viewControls.views.fit"), true)
                    .on_click(run("fit"))
                    .into_any_element(),
            );
            rows.push(rule(t));
            rows.extend(VIEWS.map(|id| {
                let glyph = match id {
                    "top" => "view-top",
                    "bottom" => "view-bottom",
                    "front" => "view-front",
                    "back" => "view-back",
                    "right" => "view-right",
                    _ => "view-left",
                };
                choice_icon(t, id, glyph, &tr!("viewControls.view", view = id)).on_click(run(id)).into_any_element()
            }));
        } else {
            let (projection, filter) = {
                let vp = self.viewport.read(cx);
                (vp.display().projection, vp.filter())
            };
            rows.push(section(t, &tr!("viewControls.projection")));
            rows.extend(Projection::ALL.map(|p| {
                let id = SharedString::from(format!("proj-{}", p.id()));
                choice(t, id, None, &p.label(), p.hint().as_deref(), p == projection, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.display(cx, |d| d.projection = p)))
                    .into_any_element()
            }));
            rows.push(rule(t));
            rows.push(section(t, &tr!("viewControls.select")));
            rows.extend(FILTERS.map(|(f, label, hint)| {
                let hint = hint.map(|h| tr!(h));
                let glyph = Some(match f {
                    Filter::Auto => "select-all",
                    Filter::Faces => "face",
                    Filter::Bodies => "body",
                });
                let id = SharedString::from(format!("sel-{label}"));
                choice(t, id, glyph, &tr!(label), hint.as_deref(), f == filter, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.viewport.update(cx, |v, cx| v.set_filter(f, cx))))
                    .into_any_element()
            }));
        }
        rows
    }

    fn display_rows(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let d = self.viewport.read(cx).display().clone();
        let paused = self.viewport.read(cx).trace_paused();
        let mut rows = vec![section(t, &tr!("viewControls.display.shading"))];
        rows.extend(ViewMode::ALL.map(|m| {
            let block = m.block();
            let (glyph, on) = (Some(m.icon()), m == d.view_mode);
            let free = block.is_none() || m.can_retry();
            let hint = block.as_deref().or(paused.as_deref().filter(|_| m == ViewMode::Pathtraced));
            let el = choice(t, m.icon(), glyph, &m.label(), hint, on, free);
            #[cfg(test)]
            let el = el.debug_selector(|| format!("mode-{}-{}", m.icon(), if free { "free" } else { "blocked" }));
            if free {
                el.on_click(cx.listener(move |this, _, _, cx| this.choose_mode(m, cx))).into_any_element()
            } else {
                el.into_any_element()
            }
        }));
        if d.view_mode == ViewMode::Pathtraced {
            let on = d.trace.realtime_while_moving;
            let tip = crate::i18n::t("viewControls.display.realtimeMovingTip");
            rows.push(
                toggle(t, "realtime-moving", crate::i18n::t("viewControls.display.realtimeMoving"), on, true)
                    .tooltip(crate::ui::tooltip::text(tip))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.display(cx, |d| d.trace.realtime_while_moving = !on)),
                    )
                    .into_any_element(),
            );
        }
        if d.view_mode == ViewMode::Matcap {
            let balls = Matcap::ALL.map(|m| {
                let id: &'static str = match m {
                    Matcap::Studio => "matcap-studio",
                    Matcap::Clay => "matcap-clay",
                    Matcap::Metal => "matcap-metal",
                    Matcap::Wax => "matcap-wax",
                };
                let tip = m.label();
                swatch(t, id, m.swatch(), m == d.matcap)
                    .tooltip(crate::ui::tooltip::text(tip))
                    .on_click(cx.listener(move |this, _, _, cx| this.display(cx, |d| d.matcap = m)))
            });
            rows.push(div().flex().gap(px(S_2)).px(px(S_2)).py(px(S_1)).children(balls).into_any_element());
            rows.push(
                toggle(t, "matcap-tint", tr!("viewControls.display.tint"), d.matcap_tint, true)
                    .on_click(cx.listener(|this, _, _, cx| this.display(cx, |d| d.matcap_tint = !d.matcap_tint)))
                    .into_any_element(),
            );
        }
        rows.push(rule(t));
        rows.push(section(t, &tr!("viewControls.overlays")));
        rows.push(
            toggle(t, "overlay-all", tr!("viewControls.overlays.show"), d.overlays.on, true)
                .on_click(cx.listener(|this, _, _, cx| this.display(cx, |d| d.overlays.on = !d.overlays.on)))
                .into_any_element(),
        );
        rows.extend(OverlayKind::ALL.map(|k| {
            let on = d.overlays.kind(k);
            let el = toggle(t, &format!("overlay-{}", k.id()), k.label(), on, d.overlays.on);
            if d.overlays.on {
                el.on_click(cx.listener(move |this, _, _, cx| this.display(cx, |d| d.overlays.set(k, !on))))
                    .into_any_element()
            } else {
                el.into_any_element()
            }
        }));
        rows.push(note(t, tr!("viewControls.overlays.note")));
        let clean = tr!(if d.overlays.on { "viewControls.overlays.clean" } else { "viewControls.overlays.back" });
        rows.push(
            wide(t, "clean-view", None, &clean, true)
                .on_click(|_, window, cx| commands::run("clean-view", window, cx))
                .into_any_element(),
        );
        rows.push(rule(t));
        rows.push(
            toggle(t, "xray", tr!("viewControls.display.xray"), d.xray, true)
                .on_click(|_, window, cx| commands::run("toggle-xray", window, cx))
                .into_any_element(),
        );
        rows.push(
            toggle(t, "wireframe", tr!("viewControls.display.wireframe"), d.wireframe, true)
                .on_click(|_, window, cx| commands::run("toggle-wireframe", window, cx))
                .into_any_element(),
        );
        rows.push(rule(t));
        rows.push(section(t, &tr!("viewControls.analysis")));
        let card = self.viewport.read(cx).inspecting().card;
        let analysis = |id: &'static str, on: bool, command: &'static str| {
            toggle(t, id, tr!(&format!("viewControls.analysis.{id}")), on, true)
                .on_click(move |_, window, cx| commands::run(command, window, cx))
                .into_any_element()
        };
        rows.push(analysis("zebra", d.zebra, "zebra"));
        if d.zebra {
            rows.push(self.stripe_options(t, d.stripes));
        }
        rows.push(analysis("curvature", d.combs, "curvature"));
        rows.push(analysis("overhang", card == Some(Card::Overhang), "draft-analysis"));
        rows.push(analysis("draft", card == Some(Card::Draft), "draft-check"));
        rows.push(analysis("colors", d.body_colors, "component-colors"));
        rows
    }

    fn stripe_options(&self, t: &Theme, stripes: Stripes) -> AnyElement {
        let vp = self.viewport.clone();
        let direction = StripeDirection::ALL
            .iter()
            .fold(Segmented::new("zebra-direction", stripes.direction.id()), |s, d| s.option(d.id(), d.label()))
            .full_width()
            .on_change(move |id, _, cx| {
                let Some(to) = StripeDirection::ALL.into_iter().find(|d| d.id() == id.as_ref()) else { return };
                vp.update(cx, |v, cx| edit_display(v, |d| d.stripes.direction = to, cx));
            });
        let (min, max) = (f32::from(Stripes::MIN_WIDTH), f32::from(Stripes::MAX_WIDTH));
        let vp = self.viewport.clone();
        let set = Rc::new(move |f: f32, cx: &mut App| {
            let width = slider_value(min, max, 1., f) as u8;
            vp.update(cx, |v, cx| edit_display(v, |d| d.stripes.width = width, cx));
        });
        let words = || text(t, FS_SMALL).text_color(t.text_dim).flex().justify_between();
        let width = words().child(tr!("viewControls.zebra.width")).child(stripes.width.to_string());
        let frac = slider_frac(min, max, f32::from(stripes.width));
        div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .px(px(S_2))
            .py(px(S_1))
            .child(words().child(tr!("viewControls.zebra.direction")))
            .child(direction)
            .child(width)
            .child(slider(t, "zebra-width", frac, Some(set)))
            .into_any_element()
    }
}

/// FundaCAD 1's tooltip of a view mode, with why Path traced stands still.
fn mode_tip(m: ViewMode, paused: Option<&str>) -> String {
    match paused {
        Some(paused) if m == ViewMode::Pathtraced => {
            tr!("viewControls.mode.tipPaused", mode = m.label(), paused = paused)
        }
        _ => m.label(),
    }
}

/// A 40px button of the column, `IconButton` in the Vue app, washed with the accent while `on`.
fn column_button(t: &Theme, glyph: &'static str, tip: impl Into<SharedString>, on: bool) -> Stateful<Div> {
    let tip = tip.into();
    let (hover, text_hover, dim, hot, wash) = (t.raised, t.text, t.text_dim, t.accent_hot, t.accent_wash);
    let el = div()
        .id(glyph)
        .size(px(compact::press(40.)))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(inner_radius(FLOAT_RADIUS, GROUP_PAD + BORDER)))
        .squircle();
    let el = motion::hover(SharedString::from(format!("view-bg-{glyph}")), el, move |d, m| {
        let lift = m.hover * (1. - m.on);
        d.bg(mix(mix(Rgb::TRANSPARENT, hover, lift), wash, m.on)).child(icon(
            glyph,
            crate::ui::icon_button::ICON,
            mix(mix(dim, text_hover, lift), hot, m.on),
        ))
    })
    .on(on);
    div().id(SharedString::from(format!("vc-{glyph}"))).child(el).tooltip(crate::ui::tooltip::text(tip))
}

/// A column button greyed out with the reason in its tooltip, as FundaCAD 1 shows a blocked Path traced.
fn blocked_button(t: &Theme, glyph: &'static str, why: SharedString) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("vc-{glyph}")))
        .size(px(compact::press(40.)))
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.45)
        .child(icon(glyph, crate::ui::icon_button::ICON, t.text_dim))
        .tooltip(crate::ui::tooltip::text(why))
}

fn choice_icon(t: &Theme, id: &'static str, glyph: &'static str, label: &str) -> motion::Transition<Stateful<Div>> {
    let el = crate::ui::text(t, crate::theme::FS_BODY)
        .id(id)
        .flex()
        .items_center()
        .gap(px(S_2))
        .h(px(t.hit(28.)))
        .px(px(S_2))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .cursor_pointer()
        .child(icon(glyph, crate::ui::tokens::ROW_ICON, t.text_dim))
        .child(label.to_string());
    motion::hover_bg(id, el, Rgb::TRANSPARENT, t.hover_wash)
}
