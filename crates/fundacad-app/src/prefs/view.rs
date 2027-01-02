//! The Preferences window, FundaCAD 1's PreferencesDialog: categories down the left, the open one's cards on the
//! right. It holds the keyboard while open; Esc, Done, the close button and a click on the scrim close it.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::announcements::{self, Level};
use super::label_size::{self, LabelSize};
use super::limit_card::LimitCard;
use super::mcp::{self, Host};
use super::navigation::{self, PivotPref, Smoothing, TwoFinger, Wheel};
use super::own_color::{self, Own};
use super::render_mode::{self, RenderMode};
use super::rotation::{self, Rotation};
use super::units::{self, Unit};
use super::{comfort, direct_edit, quick_measure, spoken_units};
use super::{Background, SIZES};
use crate::commands::{self, MODAL};
use crate::diag::logfile::{self, Level as LogLevel};
use crate::engine::limits;
use crate::files::dialog::file_dialog;
use crate::home::background::{self as home_bg, Background as HomeBg};
use crate::i18n::{t, tr};
use crate::motion::{self, mix, Transition};
use crate::overlay::{self, Choice, NoticeTime, Toast, NOTICE_TIME_KEY};
use crate::shell::layout::{self, Area};
use crate::shell::render_dock::{slider, slider_frac, slider_value};
use crate::theme::{self, custom, ActiveTheme as _, Contrast, Rgb, Theme};
use crate::ui::button::{Button, Size, Variant};
use crate::ui::controls::CHECK_R;
use crate::ui::prefs_card::{self, NavButton};
use crate::ui::reach::{self, reached, Reached};
use crate::ui::toggle::SwitchKind;
use crate::ui::tokens::*;

use crate::ui::{
    card, compact, icon, text, Choice as Opt, Control as _, IconButton, PrefsCard, Segmented, Select, Switch,
};
use crate::viewport::dwell;
use crate::viewport::look::Tangent;
use crate::viewport::studio::{BRIGHTNESS_STEP, MAX_BRIGHTNESS, MIN_BRIGHTNESS};
use crate::viewport::trace::prefs::{TracePrefs, TracerPref};
use crate::viewport::trace::rooms::Room;

/// FundaCAD 1's categories in its order, then FundaCAD 2's keyboard shortcuts, which open their own window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Appearance,
    Viewport,
    Navigation,
    Access,
    Mcp,
    Plugins,
    Updates,
    Experimental,
    Shortcuts,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Appearance,
        Page::Viewport,
        Page::Navigation,
        Page::Access,
        Page::Mcp,
        Page::Plugins,
        Page::Updates,
        Page::Experimental,
        Page::Shortcuts,
    ];

    #[cfg(feature = "shot")]
    pub fn slug(self) -> &'static str {
        match self {
            Page::Appearance => "appearance",
            Page::Viewport => "viewport",
            Page::Navigation => "navigation",
            Page::Access => "access",
            Page::Mcp => "mcp",
            Page::Plugins => "plugins",
            Page::Updates => "updates",
            Page::Experimental => "experimental",
            Page::Shortcuts => "shortcuts",
        }
    }

    fn label(self) -> String {
        t(match self {
            Page::Appearance => "prefs.tab.appearance",
            Page::Viewport => "prefs.tab.viewport",
            Page::Navigation => "prefs.tab.navigation",
            Page::Access => "prefs.tab.access",
            Page::Mcp => "prefs.tab.mcp",
            Page::Plugins => "prefs.tab.plugins",
            Page::Updates => "prefs.tab.updates",
            Page::Experimental => "prefs.tab.experimental",
            Page::Shortcuts => "prefs.tab.shortcuts",
        })
    }
}

/// The Hover delay steps, milliseconds, FundaCAD 1's slider from 0.2 to 2 s at its default and a few stops either side.
const DWELLS: [u64; 6] = [dwell::MIN_DWELL_MS, 400, 600, 800, 1200, dwell::MAX_DWELL_MS];

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;

pub struct PrefsWindow {
    page: Page,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    /// Why the last theme upload was refused.
    theme_error: Option<String>,
    /// Why the last Home picture was refused.
    home_image_error: Option<String>,
    /// Why the last language file was refused.
    pub(super) language_error: Option<String>,
    limits: Option<Entity<LimitCard>>,
    host: Host,
    scroll: ScrollHandle,
    nav_scroll: ScrollHandle,
    _focus_lost: Subscription,
}

#[derive(Default)]
struct Open(Option<Entity<PrefsWindow>>);

impl Global for Open {}

pub fn view(cx: &App) -> Option<Entity<PrefsWindow>> {
    cx.try_global::<Open>()?.0.clone()
}

pub fn open(window: &mut Window, cx: &mut App) {
    if let Some(open) = view(cx) {
        let focus = open.read(cx).focus.clone();
        window.focus(&focus, cx);
        return;
    }
    open_at(Page::Appearance, window, cx);
}

/// Opens Preferences on `page`, or turns an open one to it.
pub fn open_at(page: Page, window: &mut Window, cx: &mut App) {
    if let Some(open) = view(cx) {
        open.update(cx, |p, cx| {
            p.turn_to(page, window, cx);
            p.scroll.set_offset(Point::default());
            cx.notify();
        });
        let focus = open.read(cx).focus.clone();
        window.focus(&focus, cx);
        return;
    }
    let restore = window.focused(cx);
    let entity = cx.new(|cx| PrefsWindow {
        page,
        focus: cx.focus_handle(),
        restore,
        theme_error: None,
        home_image_error: None,
        language_error: None,
        limits: None,
        host: Host::ClaudeCode,
        scroll: ScrollHandle::new(),
        nav_scroll: ScrollHandle::new(),
        // A focused control can go away under the keys, which the shell behind would then take.
        _focus_lost: cx.on_focus_lost(window, |this: &mut PrefsWindow, window, cx| {
            if super::shortcuts::view(cx).is_none() {
                window.focus(&this.focus, cx);
            }
        }),
    });
    let focus = entity.read(cx).focus.clone();
    cx.set_global(Open(Some(entity)));
    window.focus(&focus, cx);
    cx.refresh_windows();
}

#[cfg(feature = "shot")]
pub fn scroll_for_shot(down: f32, cx: &mut App) {
    let Some(open) = view(cx) else { return };
    open.update(cx, |p, cx| {
        p.scroll.set_offset(gpui::point(px(0.), px(-down)));
        cx.notify();
    });
}

fn close(window: &mut Window, cx: &mut App) {
    let Some(open) = cx.default_global::<Open>().0.take() else { return };
    open.update(cx, |p, cx| p.leave_limits(window, cx));
    match open.read(cx).restore.clone() {
        Some(f) => window.focus(&f, cx),
        None => window.blur(cx),
    }
    cx.refresh_windows();
}

impl PrefsWindow {
    fn turn_to(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_limits(window, cx);
        self.page = page;
        cx.notify();
    }

    /// The card of the limits, made with the window its fields need and kept while its page is open.
    pub(super) fn limit_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<LimitCard> {
        self.limits.get_or_insert_with(|| cx.new(|cx| LimitCard::new(window, cx))).clone()
    }

    fn leave_limits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(card) = self.limits.take() {
            card.update(cx, |c, cx| c.leave(window, cx));
        }
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        if k.key == "escape" && !(m.control || m.platform || m.shift || m.alt) {
            cx.stop_propagation();
            // close reads this window, which is being updated while its key handler runs.
            let typed = self.limits.clone().is_some_and(|l| l.update(cx, |l, cx| l.escape(window, cx)));
            if !typed && !crate::ui::select::close_open(cx) && !crate::ui::colour_picker::close_open(cx) {
                window.defer(cx, close);
            }
        } else if let Some(back) = reach::tab(e) {
            cx.stop_propagation();
            reach::step(Some(&self.focus), back, window, cx);
        }
    }

    fn upload_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_error = None;
        let dialog = file_dialog(window)
            .set_title(t("prefs.theme.upload"))
            .add_filter(t("prefs.theme.filter"), &["css", "json"]);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = dialog.pick_file().await else { return };
            let path = picked.path().to_path_buf();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let read = match std::fs::metadata(&path) {
                Ok(m) if m.len() > custom::MAX_BYTES => Err(custom::Problem::TooLarge),
                _ => std::fs::read(&path)
                    .map_err(|e| custom::Problem::Io(e.to_string()))
                    .map(|b| String::from_utf8_lossy(&b).into_owned()),
            };
            let _ = this.update(cx, |this, cx| {
                let done = read.and_then(|text| super::add_theme(&text, &name, cx));
                this.theme_error = done.err().map(|p| p.message());
                cx.notify();
            });
        })
        .detach();
    }

    fn export_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_error = None;
        cx.notify();
        let name = match crate::files::safe_name(&theme::state(cx).exported().label) {
            name if name.is_empty() => t("prefs.theme.customFallback"),
            name => name,
        };
        let dialog = file_dialog(window)
            .set_title(t("prefs.theme.export"))
            .set_file_name(format!("{name}.css"))
            .add_filter(t("prefs.theme.filter"), &["css"]);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = dialog.save_file().await else { return };
            let path = super::css_path(picked.path());
            let _ = this.update(cx, |this, cx| {
                match super::export_theme(&path, cx) {
                    Ok(()) => {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        overlay::toast(cx, Toast::info(tr!("export.wroteOne", name = name.as_str())));
                    }
                    Err(p) => this.theme_error = Some(p.message()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_home_background(&mut self, b: HomeBg, window: &mut Window, cx: &mut Context<Self>) {
        self.home_image_error = None;
        if b == HomeBg::Image && home_bg::image_path().is_none() {
            self.choose_home_image(window, cx);
        } else {
            home_bg::set(b);
            cx.refresh_windows();
        }
    }

    fn choose_home_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.home_image_error = None;
        cx.notify();
        let dialog = file_dialog(window)
            .set_title(t("prefs.homeBackground.choose"))
            .add_filter(t("prefs.homeBackground.filter"), &["png", "jpg", "jpeg"]);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = dialog.pick_file().await else { return };
            let path = picked.path().to_path_buf();
            let stored = cx.background_spawn(async move { home_bg::store_image(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                match stored {
                    Ok(_) => home_bg::set(HomeBg::Image),
                    Err(e) => this.home_image_error = Some(e.message()),
                }
                cx.notify();
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn ask_remove_theme(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_error = None;
        cx.notify();
        let Some(name) = theme::state(cx).custom().iter().find(|c| c.id == id).map(|c| c.label.clone()) else { return };
        let choices = vec![
            Choice::danger(t("prefs.theme.remove")).icon("trash").hint(t("prefs.theme.removeBody")),
            Choice::plain(t("common.cancel")),
        ];
        let answer = overlay::confirm(window, cx, tr!("prefs.theme.removeTitle", name = name.as_str()), choices);
        cx.spawn_in(window, async move |_, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|_, cx| {
                    super::remove_theme(&id, cx);
                    overlay::toast(cx, Toast::info(tr!("prefs.theme.removeDone", name = name.as_str())));
                });
            }
        })
        .detach();
    }

    fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut body = tr!("prefs.resetAll.body", n = crate::settings::KEEP as i64);
        let changed = limits::changed();
        if !changed.is_empty() {
            body = format!("{body} {}", tr!("prefs.resetAll.limits", limits = limits::names(&changed)));
        }
        let choices = vec![
            Choice::danger(t("prefs.resetAll.confirm")).icon("history").hint(body),
            Choice::plain(t("common.cancel")),
        ];
        let answer = overlay::confirm(window, cx, t("prefs.resetAll.ask"), choices);
        cx.spawn_in(window, async move |_, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|window, cx| {
                    let done = super::reset_all(window, cx);
                    overlay::toast(cx, super::reset_toast(done));
                });
            }
        })
        .detach();
    }

    fn ask_reset_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = vec![
            Choice::danger(t("prefs.access.resetAction")).icon("history").hint(t("prefs.access.resetBody")),
            Choice::plain(t("common.cancel")),
        ];
        let answer = overlay::confirm(window, cx, t("prefs.access.resetTitle"), choices);
        cx.spawn_in(window, async move |_, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|_, cx| {
                    super::reset_access(cx);
                    overlay::toast(cx, Toast::info(t("prefs.access.resetDone")));
                });
            }
        })
        .detach();
    }

    fn appearance(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = theme::state(cx);
        let choice = state.settings().choice.clone();
        let uploaded = state.custom().iter().find(|c| c.id == choice);
        let active_custom = uploaded.is_some();
        let short = uploaded.and_then(|c| theme::shortfall::describe(&theme::shortfall::of(&c.palette)));
        let themes: Vec<(String, String)> = state
            .entries()
            .into_iter()
            .map(|e| {
                let label = match theme::palette::shipped(&e.id) {
                    Some(s) => t(s.label_key),
                    None if e.id == theme::SYSTEM_ID => t("prefs.theme.system"),
                    None => e.label.to_string(),
                };
                (e.id.to_string(), label)
            })
            .collect();
        let theme_select =
            select("prefs-theme", themes, &choice, |pick, _, cx| super::set_theme(cx, |s| s.choice = pick));
        let mut actions = vec![
            button("theme-upload", t("prefs.theme.upload"))
                .icon("import")
                .on_click(cx.listener(|this, _, w, cx| this.upload_theme(w, cx)))
                .into_any_element(),
            button("theme-export", t("prefs.theme.export"))
                .icon("export")
                .on_click(cx.listener(|this, _, w, cx| this.export_theme(w, cx)))
                .into_any_element(),
        ];
        if active_custom {
            let id = choice.clone();
            actions.push(
                button("theme-remove", t("prefs.theme.remove"))
                    .icon("trash")
                    .variant(Variant::Danger)
                    .on_click(cx.listener(move |this, _, w, cx| this.ask_remove_theme(id.clone(), w, cx)))
                    .into_any_element(),
            );
        }
        let theme_card = PrefsCard::new("pc-theme", t("prefs.theme.title"))
            .control(theme_select)
            .hint(format!("{} {}", t("prefs.theme.hint"), t("prefs.theme.uploadHint")))
            .child(div().flex().flex_wrap().gap(px(S_2)).children(actions))
            .children(self.theme_error.clone().map(|e| prefs_card::error(t_, e)))
            .children(short.map(|s| prefs_card::warning(t_, s)));
        let units = seg("prefs-unit", Unit::ALL.map(|u| (u, u.id().to_string())), units::current(), |u, _, cx| {
            units::set(u, cx)
        });
        let sizes = SIZES.into_iter().map(|s| (s, format!("{s}%"))).collect();
        let size = select("prefs-size", sizes, &super::size(), |s, w, cx| {
            super::set_size(s, w, cx);
            cx.refresh_windows();
        });
        let scale = |id, name: &str, area| {
            let scales = layout::SCALES.into_iter().map(|s| (s, format!("{s}%"))).collect();
            let pick = select(id, scales, &layout::scale(area), move |s, _, cx| {
                layout::set_scale(area, s);
                cx.refresh_windows();
            });
            let label = div().flex_1().min_w_0().child(t(name));
            div().flex().items_center().gap(px(S_2)).child(label).child(pick)
        };
        let scales = (!crate::ui::compact::on()).then(|| {
            wide(
                PrefsCard::new("pc-scale", t("prefs.scale.title"))
                    .hint(t("prefs.scale.hint"))
                    .child(scale("prefs-scale-rail", "layout.rail", Area::Rail))
                    .child(scale("prefs-scale-panels", "prefs.scale.panels", Area::Panels))
                    .child(scale("prefs-scale-values", "prefs.scale.values", Area::Values)),
            )
        });
        let home_now = home_bg::get();
        let pick_home = cx.listener(|this, b: &HomeBg, w, cx| this.pick_home_background(*b, w, cx));
        let home = seg("prefs-home-background", HomeBg::ALL.map(|b| (b, b.label())), home_now, move |b, w, cx| {
            pick_home(&b, w, cx)
        })
        .manual();
        let home_card = PrefsCard::new("pc-home-background", t("prefs.homeBackground.title"))
            .control(home)
            .hint(t("prefs.homeBackground.hint"))
            .when(home_now == HomeBg::Image, |c| {
                c.child(
                    div().flex().child(
                        button("home-bg-choose", t("prefs.homeBackground.choose"))
                            .icon("open")
                            .on_click(cx.listener(|this, _, w, cx| this.choose_home_image(w, cx))),
                    ),
                )
            })
            .children(self.home_image_error.clone().map(|e| prefs_card::error(t_, e)));
        let mut cards = vec![
            wide(theme_card),
            own_color::card(Own::Accent, t_, cx),
            own_color::card(Own::Select, t_, cx),
            wide(home_card),
            cell(PrefsCard::new("pc-units", t("prefs.units.title")).control(units).hint(t("prefs.units.hint"))),
            cell(
                PrefsCard::new("pc-size", t("prefs.size.title"))
                    .control(size)
                    .hint(tr!("prefs.size.hint", keys = t("prefs.size.keys"))),
            ),
        ];
        cards.extend(scales);
        cards.push(self.language_card(t_, cx));
        let pad = seg(
            "prefs-number-pad",
            [(0, t("prefs.pad.auto")), (1, t("prefs.pad.always")), (2, t("prefs.pad.never"))],
            crate::shell::numpad::mode(),
            |value, _, cx| crate::shell::numpad::set_mode(value, cx),
        );
        cards.push(wide(PrefsCard::new("pc-number-pad", t("prefs.pad.title")).child(pad)));
        let navigate = crate::settings::read::<bool>("penNavigation").unwrap_or(true);
        cards.push(wide(switch_card(
            "pen-navigation",
            t("prefs.pen.navigation"),
            None::<String>,
            navigate,
            move |cx| {
                crate::settings::write("penNavigation", &!navigate);
                cx.refresh_windows();
            },
        )));
        // Only a phone or tablet turns its screen.
        if crate::ui::for_fingers(cx) {
            cards.insert(0, wide(rotation_card()));
        }
        let reset = button("prefs-reset-all", t("prefs.resetAll.action"))
            .icon("history")
            .variant(Variant::Danger)
            .on_click(cx.listener(|this, _, w, cx| this.ask_reset(w, cx)));
        cards.push(wide(
            PrefsCard::new("pc-reset-all", t("prefs.resetAll.title")).control(reset).hint(t("prefs.resetAll.hint")),
        ));
        cards
    }

    fn viewport(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let backgrounds =
            Background::ALL.into_iter().map(|b| (b, t(&format!("prefs.background.{}", b.id())))).collect();
        let background = {
            // The open document may say for itself whether its environment shows.
            let v = crate::files::current(cx).map(|f| f.read(cx).viewport().clone());
            let now = v.as_ref().map_or_else(super::background, |v| v.read(cx).backdrop());
            select("prefs-background", backgrounds, &now, move |b, _, cx| match &v {
                Some(v) => v.update(cx, |v, cx| v.choose_backdrop(b, cx)),
                None => super::set_background(b, cx),
            })
        };
        let tangents = Tangent::ALL.map(|g| (g, t(&format!("prefs.tangent.{}", super::tangent_id(g)))));
        let tangent = seg("prefs-tangent-edges", tangents, super::tangent(), |g, _, cx| super::set_tangent(g, cx));
        let fov = crate::viewport::stored_fov();
        let lenses = [15u32, 25, 35, 45, 55, 70];
        let lens = lenses.into_iter().find(|d| (fov - *d as f32).abs() < 0.5).unwrap_or(0);
        let lenses = seg("prefs-fov", lenses.map(|d| (d, format!("{d}°"))), lens, |d, _, cx| {
            crate::viewport::store_fov(d as f32);
            cx.refresh_windows();
        });
        let brightness = crate::files::current(cx).map(|f| f.read(cx).viewport().clone()).map(|v| {
            let now = v.read(cx).display().studio.brightness;
            let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
                let b = slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, f);
                v.update(cx, |v, cx| {
                    if v.display().studio.brightness != b {
                        let mut d = v.display().clone();
                        d.studio.brightness = b;
                        v.set_display(d, cx);
                    }
                });
            });
            let step = BRIGHTNESS_STEP / (MAX_BRIGHTNESS - MIN_BRIGHTNESS);
            let at = slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, now);
            (now, key_slider(t_, "prefs-brightness", at, step, set).into_any_element())
        });
        let (bright_now, bright) = match brightness {
            Some((now, s)) => (now, s),
            None => {
                let at = slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, 1.);
                (1., slider(t_, "prefs-brightness", at, None).into_any_element())
            }
        };
        let trace = crate::files::current(cx)
            .map(|f| f.read(cx).viewport().read(cx).display().trace)
            .unwrap_or_else(TracePrefs::load);
        let rooms = Room::ALL.into_iter().map(|r| (r, t(r.label_key()))).collect();
        let rooms = select("prefs-environment", rooms, &trace.room, |r, _, cx| edit_trace(cx, |p| p.room = r));
        let set_bloom: Rc<dyn Fn(f32, &mut App)> =
            Rc::new(|f, cx| edit_trace(cx, |p| p.bloom = (f * 20.).round() / 20.));
        let tracers = TracerPref::ALL.map(|k| (k, t(&format!("prefs.tracer.{}", k.id()))));
        let tracer = seg("prefs-tracer", tracers, trace.tracer, |k, _, cx| {
            edit_trace(cx, |p| p.tracer = k);
            crate::viewport::trace::worker::set_pref(k);
        });
        let denoiser = crate::viewport::trace::denoiser_line();
        let modes = RenderMode::ALL.into_iter().map(|m| (m, t(&format!("prefs.renderMode.{}", m.id())))).collect();
        let now = render_mode::current();
        let mode = select("prefs-render-mode", modes, &now, |m, _, cx| render_mode::set(m, cx));
        let mode_card = PrefsCard::new("pc-render-mode", t("prefs.renderMode.title"))
            .control(mode)
            .hint(t(&format!("prefs.renderMode.{}.hint", now.id())));
        vec![
            cell(mode_card),
            cell(
                PrefsCard::new("pc-reflections", t("prefs.reflections.title"))
                    .control(rooms)
                    .hint(t("prefs.reflections.hint")),
            ),
            cell(PrefsCard::new("pc-background", t("prefs.background.title")).control(background)),
            cell(
                PrefsCard::new("pc-brightness", t("prefs.brightness.title"))
                    .control(prefs_card::readout(t_, crate::shell::render_dock::brightness_text(bright_now)))
                    .child(bright)
                    .child(prefs_card::hint(t_, t("prefs.brightness.hint"))),
            ),
            cell(PrefsCard::new("pc-tangent", t("prefs.tangent.title")).control(tangent).hint(t("prefs.tangent.hint"))),
            cell(
                PrefsCard::new("pc-bloom", t("prefs.bloom.title"))
                    .control(prefs_card::readout(t_, format!("{}%", (trace.bloom * 100.).round())))
                    .child(key_slider(t_, "prefs-bloom", trace.bloom, 0.05, set_bloom))
                    .child(prefs_card::hint(t_, t("prefs.bloom.hint"))),
            ),
            cell(
                PrefsCard::new("pc-tracer", t("prefs.tracer.title"))
                    .control(tracer)
                    .hint(t("prefs.tracer.hint"))
                    .children(denoiser.map(|d| prefs_card::hint(t_, d))),
            ),
            cell(PrefsCard::new("pc-fov", t("render.camera.fov")).child(div().flex().child(lenses))),
        ]
    }

    fn navigation(&self, t_: &Theme, cx: &App) -> Vec<AnyElement> {
        let nav = navigation::current();
        let edit = direct_edit::current();
        let smooths = Smoothing::ALL.map(|m| (m, t(&format!("prefs.smoothing.{}", m.id()))));
        let smooth =
            seg("prefs-smoothing", smooths, nav.smoothing, |m, _, cx| navigation::set(cx, |n| n.smoothing = m));
        let wheels = Wheel::ALL.map(|w| (w, t(&format!("prefs.scrolling.{}", w.id()))));
        let wheels = seg("prefs-wheel-device", wheels, nav.wheel, |w, _, cx| navigation::set(cx, |n| n.wheel = w));
        let fingers = TwoFinger::ALL.map(|f| (f, t(&format!("prefs.twoFinger.{}", f.id()))));
        let fingers =
            seg("prefs-touchpad-scroll", fingers, nav.two_finger, |f, _, cx| navigation::set(cx, |n| n.two_finger = f));
        let pivots = PivotPref::ALL.map(|p| (p, t(&format!("prefs.orbitPivot.{}", p.id()))));
        let pivots = seg("prefs-orbit-pivot", pivots, nav.pivot, |p, _, cx| navigation::set(cx, |n| n.pivot = p));
        let mouse =
            PrefsCard::new("pc-mouse-keys", t("prefs.mouseKeys.title")).child(crate::plugins::navigation::section(t_));
        vec![
            cell(
                PrefsCard::new("pc-smoothing", t("prefs.smoothing.title"))
                    .control(smooth)
                    .hint(t("prefs.smoothing.hint")),
            ),
            cell(
                PrefsCard::new("pc-orbit-pivot", t("prefs.orbitPivot.title"))
                    .child(div().flex().child(pivots))
                    .child(prefs_card::hint(t_, t("prefs.orbitPivot.hintDrag"))),
            ),
            cell(switch_card("inertia", t("prefs.inertia.title"), t("prefs.inertia.hint"), nav.inertia, |cx| {
                navigation::set(cx, |n| n.inertia = !n.inertia)
            })),
            cell(switch_card("face-drag", t("prefs.faceDrag.title"), t("prefs.faceDrag.hint"), edit.face_drag, |cx| {
                direct_edit::set(cx, |d| d.face_drag = !d.face_drag)
            })),
            cell(switch_card("edge-drag", t("prefs.edgeDrag.title"), t("prefs.edgeDrag.hint"), edit.edge_drag, |cx| {
                direct_edit::set(cx, |d| d.edge_drag = !d.edge_drag)
            })),
            cell(switch_card(
                "quick-measure",
                t("prefs.quickMeasure.title"),
                t("prefs.quickMeasure.hint"),
                quick_measure::on(),
                |cx| quick_measure::set(!quick_measure::on(), cx),
            )),
            cell(
                PrefsCard::new("pc-scrolling", t("prefs.scrolling.title"))
                    .control(wheels)
                    .hint(tr!("prefs.scrolling.hint", seen = nav.seen(cx))),
            ),
            cell(
                PrefsCard::new("pc-two-finger", t("prefs.twoFinger.title"))
                    .control(fingers)
                    .hint(t("prefs.twoFinger.hint")),
            ),
            wide(mouse),
        ]
    }

    fn access(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = theme::state(cx).settings().clone();
        let contrasts = [Contrast::System, Contrast::Standard, Contrast::More, Contrast::Maximum]
            .map(|c| (c, t(&format!("prefs.contrast.{}", super::contrast_id(c)))));
        let contrast =
            seg("prefs-contrast", contrasts, s.contrast, |c, _, cx| super::set_theme(cx, |s| s.contrast = c));
        let mut contrast_hint = t("prefs.contrast.hint");
        if s.contrast == Contrast::System {
            let level = if theme::state(cx).os_contrast() { "more" } else { "standard" };
            contrast_hint = format!("{contrast_hint} {}", tr!("prefs.contrast.systemNow", level = level));
        }
        let (motion, targets, solid) = (s.motion, s.large_targets, s.solid);
        let solid_card = if theme::state(cx).contrast() == Contrast::Standard {
            switch_card("solid", t("prefs.solid.title"), t("prefs.solid.hint"), solid, move |cx| {
                super::set_theme(cx, |s| s.solid = !solid)
            })
        } else {
            PrefsCard::new("pc-solid", t("prefs.solid.title"))
                .control(Switch::new("solid", true).kind(SwitchKind::Param).disabled(true))
                .hint(t("prefs.solid.hint"))
        };
        let reset = button("prefs-access-reset", t("prefs.access.resetAction"))
            .icon("history")
            .disabled(!super::access_chosen())
            .on_click(cx.listener(|this, _, w, cx| this.ask_reset_access(w, cx)));
        let times = NoticeTime::ALL.map(|n| {
            let key = match n {
                NoticeTime::Normal => "prefs.notice.normal",
                NoticeTime::Longer => "prefs.notice.longer",
                NoticeTime::UntilDismissed => "prefs.notice.untilDismissed",
            };
            (n.id(), t(key))
        });
        let notice = select("prefs-notice-time", times.to_vec(), &NoticeTime::saved().id(), |id, _, cx| {
            crate::settings::set(cx, NOTICE_TIME_KEY, &id);
            cx.refresh_windows();
        });
        let sizes = LabelSize::ALL.map(|s| (s, t(s.name())));
        let labels = seg("prefs-viewport-labels", sizes, label_size::current(), |s: LabelSize, _, cx| {
            crate::settings::set(cx, label_size::KEY, &s.id());
            cx.refresh_windows();
        });
        let levels = Level::ALL.map(|l| (l, t(l.name())));
        let speech = seg("prefs-announcements", levels, announcements::current(), |l: Level, _, cx| {
            crate::settings::set(cx, announcements::KEY, &l.id());
            cx.refresh_windows();
        });
        let preset = button("prefs-access-preset", t("prefs.access.presetApply")).icon("check").on_click(|_, _, cx| {
            super::preset_for_speech(cx);
            overlay::toast(cx, Toast::info(t("prefs.access.presetNote")));
        });
        let appearance = button("prefs-access-theme", t("prefs.access.theme.open"))
            .icon("componentColors")
            .on_click(cx.listener(|this, _, w, cx| this.turn_to(Page::Appearance, w, cx)));
        let manual = button("prefs-access-manual", t("prefs.accessibility.manualLink"))
            .icon("web")
            .on_click(|_, w, cx| commands::run("accessibility-manual", w, cx));
        let units = spoken_units::on();
        let roomy = comfort::on();
        let single = commands::single_keys(cx);
        let wait = dwell::hover_dwell().as_millis() as u64;
        let last = (DWELLS.len() - 1) as f32;
        let at = DWELLS.iter().position(|ms| *ms >= wait).unwrap_or(DWELLS.len() - 1);
        let set_dwell: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let ms = DWELLS[(f.clamp(0., 1.) * last).round() as usize];
            if ms != dwell::hover_dwell().as_millis() as u64 {
                dwell::set_dwell_ms(ms);
                cx.refresh_windows();
            }
        });
        vec![
            wide(
                PrefsCard::new("pc-access-preset", t("prefs.access.preset"))
                    .control(preset)
                    .hint(t("prefs.access.hint")),
            ),
            wide(
                PrefsCard::new("pc-announcements", t("prefs.verbosity.title"))
                    .control(speech)
                    .hint(t("prefs.verbosity.hint")),
            ),
            wide(switch_card("units-full", t("prefs.unitsFull.title"), t("prefs.unitsFull.hint"), units, move |cx| {
                crate::settings::set(cx, spoken_units::KEY, &!units);
                cx.refresh_windows();
            })),
            wide(
                PrefsCard::new("pc-access-theme", t("prefs.access.theme.title"))
                    .control(appearance)
                    .hint(t("prefs.access.theme.hint")),
            ),
            wide(PrefsCard::new("pc-contrast", t("prefs.contrast.title")).control(contrast).hint(contrast_hint)),
            cell(solid_card),
            cell(switch_card("motion", t("prefs.animations.title"), None::<String>, motion, move |cx| {
                super::set_theme(cx, |s| s.motion = !motion)
            })),
            cell(
                PrefsCard::new("pc-hover-dwell", t("prefs.hover.title"))
                    .control(prefs_card::readout(t_, format!("{:.2} s", wait as f32 / 1000.)))
                    .child(key_slider(t_, "prefs-hover-dwell", at as f32 / last, 1. / last, set_dwell))
                    .child(prefs_card::hint(t_, t("prefs.hover.hint"))),
            ),
            cell(switch_card("targets", t("prefs.targets.title"), t("prefs.targets.hint"), targets, move |cx| {
                super::set_theme(cx, |s| s.large_targets = !targets)
            })),
            cell(switch_card(
                "single-keys",
                t("prefs.singleKeys.title"),
                t("prefs.singleKeys.hint"),
                single,
                move |cx| commands::set_single_keys(cx, !single),
            )),
            wide(switch_card(
                "comfortable",
                t("prefs.comfortable.title"),
                t("prefs.comfortable.hint"),
                roomy,
                move |cx| {
                    crate::settings::set(cx, comfort::KEY, &!roomy);
                    comfort::apply(cx);
                },
            )),
            wide(
                PrefsCard::new("pc-viewport-labels", t("prefs.viewportLabels.title"))
                    .control(labels)
                    .hint(t("prefs.viewportLabels.hint")),
            ),
            wide(
                PrefsCard::new("pc-notice-time", t("prefs.notice.title")).control(notice).hint(t("prefs.notice.hint")),
            ),
            wide(
                PrefsCard::new("pc-access-reset", t("prefs.access.reset"))
                    .control(reset)
                    .hint(t("prefs.access.resetBody")),
            ),
            wide(div().flex().child(manual)),
        ]
    }

    fn mcp(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (reach, mode) = (crate::live::reach(), crate::live::mode());
        let reach_card = switch_card("mcp-reach", t("prefs.mcp.on"), t("prefs.mcp.onHint"), reach, move |cx| {
            crate::settings::set(cx, crate::live::REACH_KEY, &!reach);
            cx.refresh_windows();
        });
        let live = ["off", "read", "edit"].map(|id| (id, t(&format!("prefs.mcp.live.{id}"))));
        let live = seg("prefs-mcp-live", live, mode.id(), |id, _, cx| {
            crate::settings::set(cx, crate::live::LIVE_KEY, &id);
            cx.refresh_windows();
        })
        .disabled(!reach);
        let live_card = PrefsCard::new("pc-mcp-live", t("prefs.mcp.live"))
            .child(div().flex().child(live))
            .child(prefs_card::hint(t_, t("prefs.mcp.liveHint")));
        let guests = crate::live::guests(cx);
        let status = match (reach, mode, guests.len()) {
            (false, _, _) => t("prefs.mcp.statusOff"),
            (_, crate::live::Mode::Off, _) => t("prefs.mcp.statusNotShared"),
            _ if !crate::live::sharing(cx) => t("prefs.mcp.statusNotShared"),
            (_, _, 0) => t("prefs.mcp.statusNoGuest"),
            (_, m, 1) => tr!("prefs.mcp.statusOne", name = guests[0].as_str(), mode = m.id()),
            (_, m, n) => tr!("prefs.mcp.statusMany", n = n as i64, mode = m.id()),
        };
        let status = PrefsCard::new("pc-mcp-status", t("prefs.mcp.status")).child(prefs_card::hint(t_, status));
        let connect = PrefsCard::new("pc-mcp-how", t("prefs.mcp.how"));
        let connect = match mcp::server_path() {
            None => connect.child(prefs_card::hint(t_, tr!("prefs.mcp.notFound", name = mcp::exe_name()))),
            Some(server) => {
                let now = self.host;
                let pick = cx.listener(|this, h: &Host, _, cx| {
                    this.host = *h;
                    cx.notify();
                });
                let hosts = Host::ALL.map(|h| (h, t(&format!("prefs.mcp.host.{}", h.key()))));
                let hosts = seg("prefs-mcp-host", hosts, now, move |h, w, cx| pick(&h, w, cx));
                let snippet = mcp::setup(now, &server.to_string_lossy(), mcp::ARGS);
                let host_hint = match now {
                    Host::Other => t("prefs.mcp.hint.otherServer"),
                    h => t(&format!("prefs.mcp.hint.{}", h.key())),
                };
                let copied = snippet.clone();
                connect
                    .child(div().flex().child(hosts))
                    .child(prefs_card::hint(t_, host_hint))
                    .child(
                        div()
                            .p(px(S_2))
                            .rounded(px(R_MD))
                            .squircle()
                            .bg(t_.panel)
                            .border(px(BORDER))
                            .border_color(t_.line)
                            .font_family(MONO_FONT)
                            .text_size(px(FS_12))
                            .text_color(t_.text)
                            .child(snippet),
                    )
                    .child(div().flex().child(button("mcp-copy", t("prefs.mcp.copy")).icon("copy").on_click(
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                            overlay::toast(cx, Toast::info(t("prefs.mcp.copied")));
                        },
                    )))
                    .child(prefs_card::hint(t_, t("prefs.mcp.scopeServer")))
            }
        };
        vec![wide(reach_card), wide(live_card), wide(status), wide(connect)]
    }

    fn updates(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::diag::update::{self, Channel, Period};
        use crate::diag::updater::{self, Phase};
        let auto = updater::auto(cx);
        let auto_card =
            switch_card("updates-auto", t("prefs.updates.auto"), t("prefs.updates.autoHint"), auto, move |cx| {
                crate::settings::set(cx, update::SETTING, &!auto);
                cx.refresh_windows();
            });
        let periods = Period::ALL.map(|p| (p, t(&format!("prefs.updates.period.{}", p.id()))));
        let period = seg("prefs-updates-period", periods, updater::period(cx), |p, _, cx| {
            crate::settings::set(cx, update::PERIOD_KEY, &p.id());
            cx.refresh_windows();
        })
        .disabled(!auto);
        let period_card =
            PrefsCard::new("pc-updates-period", t("prefs.updates.period")).child(div().flex().child(period));
        let channels = Channel::ALL.map(|c| (c, updater::channel_label(c)));
        let icons = Channel::ALL.map(|c| Some(c.icon()));
        let channel = icon_seg("prefs-updates-channel", channels, icons, updater::channel(cx), |c, _, cx| {
            crate::settings::set(cx, update::CHANNEL_KEY, &c.id());
            updater::forget(cx);
            cx.refresh_windows();
        });
        let channel_card = PrefsCard::new("pc-updates-channel", t("prefs.updates.channel"))
            .child(div().flex().child(channel))
            .children(Channel::ALL.map(|c| prefs_card::hint(t_, t(&format!("{}.hint", c.label_key())))))
            .child(prefs_card::hint(t_, t("prefs.updates.channelPick")));
        let (phase, found, said) =
            updater::state(cx).map(|s| (s.phase.clone(), s.found.clone(), s.said.clone())).unwrap_or_default();
        let busy = phase != Phase::Idle;
        let mut status = PrefsCard::new("pc-updates-status", tr!("updates.version", version = updater::VERSION))
            .child(prefs_card::hint(t_, updater::last_check_text(updater::last_check(), updater::now_secs())));
        if let Some(line) = updater::phase_text(&phase).or(said) {
            status = status.child(prefs_card::hint(t_, line));
        }
        let check = button("updates-check", t("prefs.updates.checkNow")).icon("sync").disabled(busy);
        let mut actions = vec![check.on_click(|_, _, cx| updater::check_now(cx)).into_any_element()];
        let manual = updater::manual_reason();
        match (&found, &manual) {
            (Some(r), None) if r.asset.is_some() => {
                let (glyph, label) = if r.downgrade {
                    ("history", t("updates.installOlder"))
                } else {
                    ("sync", updater::install_label())
                };
                let go = Button::new("updates-install", label).icon(glyph).primary().size(Size::Pref).disabled(busy);
                actions.push(go.on_click(|_, w, cx| updater::install_found(w, cx)).into_any_element());
                if let Some(hint) = updater::install_hint() {
                    status = status.child(prefs_card::hint(t_, hint));
                }
            }
            (Some(_), _) | (None, Some(_)) => {
                let page = button("updates-page", t("updates.downloadPage"))
                    .icon("import")
                    .on_click(|_, _, cx| cx.open_url(update::DOWNLOAD_URL));
                actions.push(page.into_any_element());
            }
            (None, None) => {}
        }
        if let Some(why) = manual {
            status = status.child(prefs_card::hint(t_, why));
        }
        let status = status.child(div().flex().flex_wrap().gap(px(S_2)).children(actions));
        vec![wide(auto_card), wide(period_card), wide(channel_card), wide(status)]
    }

    fn plugins(&self, t_: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let browsing = crate::plugins::browse::showing(cx);
        let tabs = crate::ui::Tabs::new("plugins-tabs", if browsing { "browse" } else { "installed" })
            .tab("installed", t("plugins.tab.installed"), false)
            .tab("browse", t("plugins.tab.browse"), false)
            .on_change(|v, _, cx| crate::plugins::browse::show(v.as_ref() == "browse", cx));
        let add = wide(
            PrefsCard::new("pc-plugins-add", t("plugins.add.title"))
                .hint(t("plugins.add.package"))
                .child(crate::plugins::manager::add(t_, cx)),
        );
        let pending = crate::plugins::manager::pending(cx);
        let mut cards = vec![wide(tabs)];
        if browsing {
            if pending {
                cards.push(add);
            }
            cards.extend(crate::plugins::browse::view(t_, window, cx).into_iter().map(wide));
            return cards;
        }
        let installed = wide(
            PrefsCard::new("pc-plugins", t("plugins.title"))
                .child(crate::plugins::manager::list(t_, cx))
                .child(prefs_card::hint(t_, t("plugins.offKeepsData"))),
        );
        if pending {
            cards.extend([add, installed]);
        } else {
            cards.extend([installed, add]);
        }
        cards
    }

    fn experimental(&mut self, t_: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut cards = vec![wide(prefs_card::warning(t_, t("prefs.experimental.warning")))];
        let levels = LogLevel::ALL.map(|l| (l, t(&format!("prefs.experimental.logLevel.{}", l.id()))));
        let level = seg("prefs-log-level", levels, logfile::level(), |l, _, cx| {
            logfile::set_level(l);
            if !logfile::overridden() {
                crate::settings::write(logfile::SETTING, &l.id());
            }
            cx.refresh_windows();
        });
        let mut hint = t("prefs.experimental.logLevel.hint");
        if logfile::overridden() {
            hint = format!("{hint} {}", t("prefs.experimental.logLevel.overridden"));
        }
        cards.push(wide(
            PrefsCard::new("pc-log-level", t("prefs.experimental.logLevel.title")).control(level).hint(hint),
        ));
        let open = Button::new("prefs-open-tracer", t("render.tracer.open"))
            .icon("view-pathtraced")
            .size(Size::Pref)
            .disabled(crate::home::is_shown(cx))
            .on_click(|_, window, cx| {
                close(window, cx);
                crate::commands::run_later(crate::shell::render_dock::TRACER, window, cx);
            });
        cards.push(wide(
            PrefsCard::new("pc-tracer", t("render.tracer.heading")).control(open).hint(t("render.tracer.moved")),
        ));
        cards.push(wide(self.limit_card(window, cx)));
        cards
    }
}

impl Render for PrefsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t_ = cx.theme().clone();
        let t_ = &t_;
        let mut context = KeyContext::default();
        context.add(MODAL);
        context.add(reach::OWNS_TAB);
        let cards = match self.page {
            Page::Appearance => self.appearance(t_, cx),
            Page::Viewport => self.viewport(t_, cx),
            Page::Navigation => self.navigation(t_, cx),
            Page::Access => self.access(t_, cx),
            Page::Mcp => self.mcp(t_, cx),
            Page::Plugins => self.plugins(t_, window, cx),
            Page::Updates => self.updates(t_, cx),
            Page::Experimental => self.experimental(t_, window, cx),
            Page::Shortcuts => Vec::new(),
        };
        let nav = Page::ALL.into_iter().enumerate().map(|(i, page)| {
            NavButton::new(("tab", i), page.label()).selected(page == self.page).on_click(cx.listener(
                move |this, _, w, cx| {
                    if page == Page::Shortcuts {
                        super::shortcuts::toggle(w, cx);
                        return;
                    }
                    this.turn_to(page, w, cx);
                },
            ))
        });
        let (compact, now) = (compact::on(), compact::now());
        let panel = frame(t_, "prefs", t("prefs.title"), |w, cx| close(w, cx))
            .track_focus(&self.focus)
            .key_context(context)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .when(now.upright, |d| d.flex_col())
                    .flex_1()
                    .min_h_0()
                    .when(!now.tight, |d| {
                        d.child(reach::pane(
                            &self.nav_scroll,
                            nav_column("prefs-nav", t_).track_scroll(&self.nav_scroll).children(nav),
                        ))
                    })
                    .child(reach::pane(
                        &self.scroll,
                        div()
                            .id("prefs-pane")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p(px(if compact { S_3 } else { S_5 }))
                            .flex()
                            .flex_col()
                            .child(prefs_card::pane_title(t_, self.page.label()).mb(px(S_4)))
                            .child(div().flex().flex_wrap().gap(px(S_3)).children(cards)),
                    )),
            )
            // Its close mark does the same and a low window has no height for both.
            .when(!compact, |d| {
                d.child(foot(t_).child(
                    Button::new("done", t("prefs.done")).primary().size(Size::Pref).on_click(|_, w, cx| close(w, cx)),
                ))
            });
        compact::scrim(div(), 0.)
            .id("prefs-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t_.scrim_flat)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, cx| close(w, cx))
            .child(reach::dialog(&self.focus, panel))
    }
}

/// `.modal-panel.prefs-panel` with its `.modal-head`, shared with the shortcuts page.
pub(super) fn frame(
    t_: &Theme,
    id: &'static str,
    title: String,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let tip = t("common.close");
    // GPUI has no backdrop blur, so the glass wash would show Home through the panel.
    let mut look = card::look(t_, card::Kind::Glass);
    look.bg = t_.panel;
    look.apply(div().id(id))
        .flex()
        .flex_col()
        .overflow_hidden()
        .occlude()
        .w(px(prefs_card::PANEL_W))
        .h(px(prefs_card::PANEL_H))
        .max_w(relative(prefs_card::PANEL_MAX.0))
        .max_h(relative(prefs_card::PANEL_MAX.1))
        .when(compact::on(), |d| d.size_full().max_w_full().max_h_full())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .p(px(S_5))
                .when(compact::on(), |d| d.py(px(S_1)).pl(px(S_4)).pr(px(S_1)))
                .border_b(px(BORDER))
                .border_color(t_.line)
                .child(prefs_card::title_look(t_).apply(div()).child(title))
                .child(
                    IconButton::new(SharedString::from(format!("{id}-close")), "close")
                        .card()
                        .title(tip)
                        .on_click(move |_, w, cx| close(w, cx)),
                ),
        )
}

/// `.prefs-nav`.
pub(super) fn nav_column(id: &'static str, t_: &Theme) -> Stateful<Div> {
    let nav = div().id(id).flex_none().flex().gap(px(S_1));
    if compact::now().upright {
        return nav.p(px(S_1)).border_b(px(BORDER)).border_color(t_.line).overflow_x_scroll();
    }
    nav.w(px(prefs_card::NAV_W))
        .flex_col()
        .px(px(S_3))
        .py(px(S_4))
        .border_r(px(BORDER))
        .border_color(t_.line)
        .overflow_y_scroll()
}

/// `.modal-foot`.
pub(super) fn foot(t_: &Theme) -> Div {
    div().flex().justify_end().gap(px(S_3)).p(px(S_5)).border_t(px(BORDER)).border_color(t_.line)
}

fn rotation_card() -> PrefsCard {
    let now = rotation::current();
    let choices = Rotation::ALL.into_iter().map(|r| {
        Button::new(format!("prefs-rotation-{}", r.id()), t(&format!("prefs.rotation.{}", r.id())))
            .icon(r.icon())
            .size(Size::Pref)
            .selected(r == now)
            .tab_stop()
            .on_click(move |_, _, cx| rotation::set(r, cx))
            .into_any_element()
    });
    PrefsCard::new("pc-rotation", t("prefs.rotation.title")).hint(t("prefs.rotation.hint")).child(row(choices))
}

/// A `.pref-seg` over `items`, `now` on, calling `pick` with the one pressed.
fn seg<T: Copy + PartialEq + 'static, const N: usize>(
    id: &'static str,
    items: [(T, String); N],
    now: T,
    pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Segmented {
    icon_seg(id, items, [None; N], now, pick)
}

/// [`seg`] with an icon ahead of each label that has one.
fn icon_seg<T: Copy + PartialEq + 'static, const N: usize>(
    id: &'static str,
    items: [(T, String); N],
    icons: [Option<&'static str>; N],
    now: T,
    pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Segmented {
    let at = items.iter().position(|(v, _)| *v == now).map(|i| i.to_string()).unwrap_or_default();
    let s = items.iter().zip(icons).enumerate().fold(Segmented::new(id, at).wraps(), |s, (i, ((_, l), icon))| {
        let s = s.option(i.to_string(), l.clone());
        match icon {
            Some(icon) => s.icon_last(icon),
            None => s,
        }
    });
    let values = items.map(|(v, _)| v);
    s.on_change(move |i, w, cx| {
        if let Some(v) = i.parse::<usize>().ok().and_then(|i| values.get(i)) {
            pick(*v, w, cx)
        }
    })
}

/// A `.pref-card .sm-select` over `items`, `now` shown.
pub(super) fn select<T: Clone + PartialEq + 'static>(
    id: &'static str,
    items: Vec<(T, String)>,
    now: &T,
    pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let at = items.iter().position(|(v, _)| v == now).map(|i| i.to_string()).unwrap_or_default();
    let options = items.iter().enumerate().map(|(i, (_, l))| Opt::new(i.to_string(), l.clone())).collect();
    let values: Vec<T> = items.into_iter().map(|(v, _)| v).collect();
    // Tests find which choice a select shows by its id and index.
    #[cfg(test)]
    let selector = format!("{id}={at}");
    let select = Select::new(id, options, at).pref().on_change(move |i, w, cx| {
        if let Some(v) = i.parse::<usize>().ok().and_then(|i| values.get(i)) {
            pick(v.clone(), w, cx)
        }
    });
    let el = div().flex_none().max_w(relative(prefs_card::SELECT_MAX_W)).child(select);
    #[cfg(test)]
    let el = el.debug_selector(|| selector);
    el.into_any_element()
}

/// A card whose head is a switch's label, `label.pref-head` with a `.param-switch`.
fn switch_card(
    id: &'static str,
    title: String,
    hint: impl Into<Option<String>>,
    on: bool,
    flip: impl Fn(&mut App) + 'static,
) -> PrefsCard {
    let flip = Rc::new(flip);
    let pressed = flip.clone();
    let switch = Switch::new(id, on).kind(SwitchKind::Param).on_click(move |_, _, cx| {
        // The head would flip it back.
        cx.stop_propagation();
        pressed(cx)
    });
    let card = PrefsCard::new(SharedString::from(format!("pc-{id}")), title)
        .control(switch)
        .on_head_click(move |_, _, cx| flip(cx));
    match hint.into() {
        Some(h) => card.hint(h),
        None => card,
    }
}

/// `.pref-card .btn`.
pub(super) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id, label).variant(Variant::Secondary).size(Size::Pref)
}

pub(crate) fn row(items: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div().flex().flex_wrap().gap(px(S_1)).children(items).into_any_element()
}

/// The compact window that still fits two cards beside each other.
const TWO_COLUMNS: f32 = 800.;

/// `.pref-card` in `.prefs-grid`: half the pane, two to a row, the last one alone keeping its half.
fn cell(el: impl IntoElement) -> AnyElement {
    if compact::on() && compact::now().w < TWO_COLUMNS {
        return wide(el);
    }
    div().flex_grow(1.).flex_basis(relative(0.45)).max_w(relative(0.5)).min_w_0().child(el).into_any_element()
}

/// `.pref-card.wide`: the whole row.
pub(super) fn wide(el: impl IntoElement) -> AnyElement {
    div().w_full().flex_basis(relative(1.)).child(el).into_any_element()
}

/// A render dock slider that also takes the arrow keys, `step` of its range a press.
pub(crate) fn key_slider(
    t_: &Theme,
    id: &'static str,
    frac: f32,
    step: f32,
    set: reach::SetFrac,
) -> Reached<Stateful<Div>> {
    reach::slider(id, slider(t_, id, frac, Some(set.clone())), frac, step.max(0.01), set)
}

pub(crate) fn chip(
    t_: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Reached<Transition<Stateful<Div>>> {
    let (hover, edge, accent, wash, hot, dim) =
        (t_.hover_wash, t_.control_edge, t_.accent, t_.accent_wash, t_.accent_hot, t_.text_dim);
    let id = id.into();
    let el = text(t_, FS_SMALL)
        .id(id.clone())
        .h(px(t_.hit(26.)))
        .px(px(S_3))
        .flex()
        .items_center()
        .rounded(px(R_LG))
        .squircle()
        .border_1()
        .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
        .when(!on, |d| d.cursor_pointer())
        .child(label.into());
    // `.ui-segment`: background and colour on --t-fast, the hover wash only while not selected.
    let el = motion::hover(id.clone(), el, move |d, m| {
        d.bg(mix(mix(Rgb::TRANSPARENT, hover, m.hover * (1. - m.on)), wash, m.on))
            .border_color(mix(edge, accent, m.on))
            .text_color(mix(dim, hot, m.on))
    })
    .on(on);
    reached(id, el)
}

/// A themed checkbox with its label, the whole row toggling it.
pub(crate) fn checkbox(
    t_: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Reached<Stateful<Div>> {
    let id = id.into();
    reached(id.clone(), checkbox_with(t_, id, label.into(), on).rounded(px(R_SM)).squircle())
}

fn checkbox_with(t_: &Theme, id: ElementId, label: SharedString, on: bool) -> Stateful<Div> {
    let (edge, accent, ink) = (t_.control_edge, t_.accent, t_.on_accent);
    let mark = div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CHECK_R))
        .squircle()
        .border_1();
    // `.ui-checkbox-mark`: the fill on --t-fast, the tick fading in from 0.6 of its size.
    let mark = motion::toggle((id.clone(), "mark"), on, mark, move |d, m| {
        d.bg(mix(Rgb::TRANSPARENT, accent, m.on))
            .border_color(mix(edge, accent, m.on))
            .when(m.on > 0., |d| d.child(icon("check", 12. * (0.6 + 0.4 * m.on), ink).opacity(m.on)))
    });
    text(t_, FS_BODY)
        .id(id)
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_h(px(t_.hit(24.)))
        .cursor_pointer()
        .font_weight(W_MEDIUM)
        .child(mark)
        .child(label)
}

/// Changes the render preferences the tracer backs on the open viewport, which saves them.
fn edit_trace(cx: &mut App, f: impl FnOnce(&mut TracePrefs)) {
    let Some(v) = crate::files::current(cx).map(|f| f.read(cx).viewport().clone()) else {
        let mut p = TracePrefs::load();
        f(&mut p);
        p.save();
        cx.refresh_windows();
        return;
    };
    v.update(cx, |v, cx| {
        let mut d = v.display().clone();
        f(&mut d.trace);
        v.set_display(d, cx);
    });
}
