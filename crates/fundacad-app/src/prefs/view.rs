//! The Preferences window, FundaCAD 1's PreferencesDialog: categories down the left, the open one's cards on the
//! right. It holds the keyboard while open; Esc, Done, the close button and a click on the scrim close it.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::tooltip::Tooltip;

use super::mcp::{self, Host};
use super::navigation::{self, PivotPref, TwoFinger, Wheel};
use super::units::{self, Unit};
use super::{Background, SIZES};
use crate::commands::{self, MODAL};
use crate::home::background::{self as home_bg, Background as HomeBg};
use crate::i18n::{self, t, tr};
use crate::motion::{self, hover_bg, mix, Transition};
use crate::overlay::{self, Choice, Toast};
use crate::shell::render_dock::{slider, slider_frac, slider_value};
use crate::theme::Rgb;
use crate::theme::{
    self, custom, ActiveTheme as _, Contrast, Theme, FS_BODY, FS_DISPLAY, FS_SMALL, FS_TITLE, MONO_FONT, R_LG, R_MD,
    R_SM, S_1, S_2, S_3, S_4, S_5,
};
use crate::theme::{W_MEDIUM, W_SEMIBOLD};
use crate::ui::{icon, icon_button, solid_card, text};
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
    Experimental,
    Shortcuts,
}

impl Page {
    const ALL: [Page; 8] = [
        Page::Appearance,
        Page::Viewport,
        Page::Navigation,
        Page::Access,
        Page::Mcp,
        Page::Plugins,
        Page::Experimental,
        Page::Shortcuts,
    ];

    fn label(self) -> String {
        t(match self {
            Page::Appearance => "prefs.tab.appearance",
            Page::Viewport => "prefs.tab.viewport",
            Page::Navigation => "prefs.tab.navigation",
            Page::Access => "prefs.tab.access",
            Page::Mcp => "prefs.tab.mcp",
            Page::Plugins => "prefs.tab.plugins",
            Page::Experimental => "prefs.tab.experimental",
            Page::Shortcuts => "prefs.tab.shortcuts",
        })
    }
}

/// The Smoothing steps, seconds, FundaCAD 1's slider from 0 to 0.3 at its default and a few stops either side.
const SMOOTH_STEP: f32 = 0.005;
/// FundaCAD 1's Experimental limits and their defaults, shown inert until the path tracer reads them.
const LIMITS: [(&str, &str, bool); 7] = [
    ("envWidth", "2048", false),
    ("sampleCap", "256", true),
    ("batterySampleCap", "64", true),
    ("bounces", "6", true),
    ("firefly", "10", true),
    ("traceScale", "Auto", true),
    ("pictureMegapixels", "8.3", true),
];
const TRIANGLES: (&str, &str) = ("triangleBudget", "3");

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
    host: Host,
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
            p.page = page;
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
        host: Host::ClaudeCode,
    });
    let focus = entity.read(cx).focus.clone();
    cx.set_global(Open(Some(entity)));
    window.focus(&focus, cx);
    cx.refresh_windows();
}

fn close(window: &mut Window, cx: &mut App) {
    let Some(open) = cx.default_global::<Open>().0.take() else { return };
    match open.read(cx).restore.clone() {
        Some(f) => window.focus(&f, cx),
        None => window.blur(cx),
    }
    cx.refresh_windows();
}

impl PrefsWindow {
    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        if k.key == "escape" && !(m.control || m.platform || m.shift || m.alt) {
            cx.stop_propagation();
            close(window, cx);
        }
    }

    fn upload_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_error = None;
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(t("prefs.theme.upload"))
            .add_filter(t("prefs.theme.filter"), &["json"]);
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
        let dialog = rfd::AsyncFileDialog::new()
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
            Choice::danger(t("prefs.theme.remove")).hint(t("prefs.theme.removeBody")),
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

    fn appearance(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lang = i18n::setting();
        let mut langs = vec![(i18n::SYSTEM.to_string(), t("prefs.theme.system"))];
        langs.extend(i18n::choices().into_iter().map(|c| (c.code, c.native)));
        let langs = langs.into_iter().enumerate().map(|(i, (code, label))| {
            chip(t_, ("lang", i), label, code == lang)
                .on_click(move |_, _, cx| {
                    i18n::choose(cx, &code);
                })
                .into_any_element()
        });
        let state = theme::state(cx);
        let choice = state.settings().choice.clone();
        let active_custom = state.custom().iter().any(|c| c.id == choice);
        let themes: Vec<(String, SharedString)> = state
            .entries()
            .into_iter()
            .map(|e| {
                let label = if e.id == theme::SYSTEM_ID { t("prefs.theme.system").into() } else { e.label };
                (e.id.to_string(), label)
            })
            .collect();
        let shown = themes.iter().find(|(id, _)| *id == choice).map(|(_, l)| l.clone()).unwrap_or_default();
        let current = choice.clone();
        let theme_select = select(t_, "prefs-theme", shown).on_click(move |e, window, cx| {
            let rows = themes
                .iter()
                .map(|(id, label)| {
                    let pick = id.clone();
                    let mut item = overlay::MenuItem::call(label.clone(), move |_, cx| {
                        let pick = pick.clone();
                        super::set_theme(cx, |s| s.choice = pick)
                    });
                    item.checked = Some(*id == current);
                    overlay::MenuRow::Item(item)
                })
                .collect();
            overlay::open_menu(window, cx, e.position(), rows);
        });
        let mut actions = vec![button(t_, "theme-upload", t("prefs.theme.upload"), false)
            .on_click(cx.listener(|this, _, w, cx| this.upload_theme(w, cx)))
            .into_any_element()];
        if active_custom {
            let id = choice.clone();
            actions.push(
                button(t_, "theme-remove", t("prefs.theme.remove"), false)
                    .on_click(cx.listener(move |this, _, w, cx| this.ask_remove_theme(id.clone(), w, cx)))
                    .into_any_element(),
            );
        }
        let theme_body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(hint(t_, format!("{} {}", t("prefs.theme.hint"), t("prefs.theme.uploadHint"))))
            .child(div().flex().gap(px(S_2)).children(actions))
            .when_some(self.theme_error.clone(), |d, e| d.child(text(t_, FS_SMALL).text_color(t_.error).child(e)))
            .into_any_element();
        let pack = super::icons::current();
        let packs = super::icons::Pack::ALL.into_iter().map(|p| {
            chip(t_, ("icon-pack", p as usize), t(&format!("prefs.icons.{}", p.id())), p == pack)
                .on_click(move |_, _, cx| super::icons::set(p, cx))
                .into_any_element()
        });
        let unit = units::current();
        let unit_chips = Unit::ALL.into_iter().map(|u| {
            chip(t_, ("unit", u as usize), u.id(), u == unit)
                .on_click(move |_, _, cx| units::set(u, cx))
                .into_any_element()
        });
        let now = super::size();
        let sizes = SIZES.into_iter().map(|s| {
            chip(t_, ("size", s as usize), format!("{s}%"), s == now)
                .on_click(move |_, w, cx| {
                    super::set_size(s, w, cx);
                    cx.refresh_windows();
                })
                .into_any_element()
        });
        let home_now = home_bg::get();
        let home_chips = HomeBg::ALL.into_iter().map(|b| {
            chip(t_, ("home-bg", b as usize), b.label(), b == home_now)
                .on_click(cx.listener(move |this, _, w, cx| this.pick_home_background(b, w, cx)))
                .into_any_element()
        });
        let home_body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(row(home_chips))
            .child(hint(t_, t("prefs.homeBackground.hint")))
            .when(home_now == HomeBg::Image, |d| {
                d.child(
                    div().flex().gap(px(S_2)).child(
                        button(t_, "home-bg-choose", t("prefs.homeBackground.choose"), false)
                            .on_click(cx.listener(|this, _, w, cx| this.choose_home_image(w, cx))),
                    ),
                )
            })
            .when_some(self.home_image_error.clone(), |d, e| d.child(text(t_, FS_SMALL).text_color(t_.error).child(e)))
            .into_any_element();
        vec![
            wide(head_card(t_, t("prefs.theme.title"), theme_select.into_any_element(), theme_body)),
            card(t_, t("prefs.icons.title"), None, row(packs)),
            wide(card_body(t_, t("prefs.homeBackground.title"), None, home_body)),
            card(t_, t("prefs.units.title"), Some(t("prefs.units.hint")), row(unit_chips)),
            card(t_, t("prefs.language.title"), Some(t("prefs.language.hint")), row(langs)),
            card(t_, t("prefs.size.title"), Some(tr!("prefs.size.hint", keys = t("prefs.size.keys"))), row(sizes)),
        ]
    }

    fn viewport(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = super::background();
        let chips = Background::ALL.into_iter().map(|b| {
            chip(t_, ("bg", b as usize), t(&format!("prefs.background.{}", b.id())), b == now)
                .on_click(move |_, _, cx| super::set_background(b, cx))
                .into_any_element()
        });
        let tangent = super::tangent();
        let tangents = Tangent::ALL.into_iter().map(|g| {
            chip(t_, ("tangent", g as usize), t(&format!("prefs.tangent.{}", super::tangent_id(g))), g == tangent)
                .on_click(move |_, _, cx| super::set_tangent(g, cx))
                .into_any_element()
        });
        let fov = crate::viewport::stored_fov();
        let lenses = [15u32, 25, 35, 45, 55, 70].into_iter().map(|d| {
            chip(t_, ("fov", d as usize), format!("{d}°"), (fov - d as f32).abs() < 0.5)
                .on_click(move |_, _, cx| {
                    crate::viewport::store_fov(d as f32);
                    cx.refresh_windows();
                })
                .into_any_element()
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
            (now, slider(t_, "prefs-brightness", slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, now), Some(set)))
        });
        let (bright_now, bright) = match brightness {
            Some((now, s)) => (now, s),
            None => (1., slider(t_, "prefs-brightness", slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, 1.), None)),
        };
        let trace =
            crate::files::current(cx).map(|f| f.read(cx).viewport().read(cx).display().trace).unwrap_or_default();
        let rooms = Room::ALL.into_iter().enumerate().map(|(i, r)| {
            chip(t_, ("room", i), t(r.label_key()), r == trace.room)
                .on_click(move |_, _, cx| edit_trace(cx, |p| p.room = r))
                .into_any_element()
        });
        let set_bloom: Rc<dyn Fn(f32, &mut App)> =
            Rc::new(|f, cx| edit_trace(cx, |p| p.bloom = (f * 20.).round() / 20.));
        let tracers =
            [TracerPref::Auto, TracerPref::Native, TracerPref::Webgpu].into_iter().enumerate().map(|(i, k)| {
                let id = match k {
                    TracerPref::Auto => "auto",
                    TracerPref::Native => "native",
                    TracerPref::Webgpu => "webgpu",
                };
                let el = chip(t_, ("tracer", i), t(&format!("prefs.tracer.{id}")), k == trace.tracer);
                if k == TracerPref::Webgpu {
                    off(el).into_any_element()
                } else {
                    el.on_click(move |_, _, cx| edit_trace(cx, |p| p.tracer = k)).into_any_element()
                }
            });
        let denoiser = crate::viewport::trace::denoiser_line();
        vec![
            head_hint_card(t_, t("prefs.reflections.title"), row(rooms), t("prefs.reflections.hint")),
            head_hint_card(t_, t("prefs.background.title"), row(chips), None),
            card(
                t_,
                format!("{}  {}", t("prefs.brightness.title"), crate::shell::render_dock::brightness_text(bright_now)),
                Some(t("prefs.brightness.hint")),
                bright.into_any_element(),
            ),
            head_hint_card(t_, t("prefs.tangent.title"), row(tangents), t("prefs.tangent.hint")),
            card(
                t_,
                format!("{}  {}%", t("prefs.bloom.title"), (trace.bloom * 100.).round()),
                Some(t("prefs.bloom.hint")),
                slider(t_, "prefs-bloom", trace.bloom, Some(set_bloom)).into_any_element(),
            ),
            head_hint_card(
                t_,
                t("prefs.tracer.title"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(S_2))
                    .child(row(tracers))
                    .children(denoiser.map(|d| hint(t_, d)))
                    .into_any_element(),
                t("prefs.tracer.hint"),
            ),
            card(
                t_,
                None::<String>,
                None,
                off(div()
                    .flex()
                    .flex_col()
                    .gap(px(S_2))
                    .child(checkbox(t_, "prefs-performance", t("prefs.performance.title"), false))
                    .child(hint(t_, t("prefs.performance.hint")))
                    .child(checkbox(t_, "prefs-potato", t("prefs.potato.title"), false))
                    .child(hint(t_, t("prefs.potato.hint")))),
            ),
            card(t_, t("render.camera.fov"), None, row(lenses)),
        ]
    }

    fn navigation(&self, t_: &Theme) -> Vec<AnyElement> {
        let nav = navigation::current();
        let set_smooth: Rc<dyn Fn(f32, &mut App)> = Rc::new(|f, cx| {
            let s = slider_value(0., navigation::MAX_SMOOTH, SMOOTH_STEP, f);
            if (s - navigation::current().smooth_time).abs() > 1e-6 {
                navigation::set(cx, |n| n.smooth_time = s);
            }
        });
        let smooth =
            slider(t_, "prefs-smoothing", slider_frac(0., navigation::MAX_SMOOTH, nav.smooth_time), Some(set_smooth));
        let wheels = Wheel::ALL.into_iter().map(|w| {
            chip(t_, ("wheel", w as usize), t(&format!("prefs.scrolling.{}", w.id())), w == nav.wheel)
                .on_click(move |_, _, cx| navigation::set(cx, |n| n.wheel = w))
                .into_any_element()
        });
        let fingers = TwoFinger::ALL.into_iter().map(|f| {
            chip(t_, ("two-finger", f as usize), t(&format!("prefs.twoFinger.{}", f.id())), f == nav.two_finger)
                .on_click(move |_, _, cx| navigation::set(cx, |n| n.two_finger = f))
                .into_any_element()
        });
        let pivots = PivotPref::ALL.into_iter().map(|p| {
            chip(t_, ("pivot", p as usize), t(&format!("prefs.orbitPivot.{}", p.id())), p == nav.pivot)
                .on_click(move |_, _, cx| navigation::set(cx, |n| n.pivot = p))
                .into_any_element()
        });
        let readout = format!("{} s", (nav.smooth_time * 1000.).round() / 1000.);
        let mut cards = vec![
            card(
                t_,
                format!("{}  {readout}", t("prefs.smoothing.title")),
                Some(t("prefs.smoothing.hint")),
                smooth.into_any_element(),
            ),
            card(t_, t("prefs.orbitPivot.title"), Some(t("prefs.orbitPivot.hintDrag")), row(pivots)),
            card(
                t_,
                None::<String>,
                Some(t("prefs.inertia.hint")),
                checkbox(t_, "inertia", t("prefs.inertia.title"), nav.inertia)
                    .on_click(move |_, _, cx| navigation::set(cx, |n| n.inertia = !n.inertia))
                    .into_any_element(),
            ),
            card(t_, t("prefs.scrolling.title"), Some(tr!("prefs.scrolling.hint", seen = "other")), row(wheels)),
            card(t_, t("prefs.twoFinger.title"), Some(t("prefs.twoFinger.hint")), row(fingers)),
        ];
        cards.push(card(
            t_,
            None::<String>,
            Some(t("prefs.classic.hint")),
            off(checkbox(t_, "prefs-classic-camera", t("prefs.classic.title"), false)),
        ));
        cards.extend(radial_cards(t_));
        cards
    }

    fn access(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = theme::state(cx).settings().clone();
        let contrasts = [Contrast::Standard, Contrast::More, Contrast::Maximum].into_iter().map(|c| {
            chip(t_, ("contrast", c as usize), t(&format!("prefs.contrast.{}", super::contrast_id(c))), c == s.contrast)
                .on_click(move |_, _, cx| super::set_theme(cx, |s| s.contrast = c))
                .into_any_element()
        });
        let motion = [(true, "prefs.animations.on"), (false, "prefs.animations.off")].into_iter().map(|(on, key)| {
            chip(t_, ("motion", usize::from(on)), t(key), on == s.motion)
                .on_click(move |_, _, cx| super::set_theme(cx, |s| s.motion = on))
                .into_any_element()
        });
        let targets = s.large_targets;
        let single = commands::single_keys(cx);
        let wait = dwell::hover_dwell().as_millis() as u64;
        let dwells = DWELLS.into_iter().map(|ms| {
            chip(t_, ("dwell", ms as usize), format!("{:.2} s", ms as f32 / 1000.), ms == wait)
                .on_click(move |_, _, cx| {
                    dwell::set_dwell_ms(ms);
                    cx.refresh_windows();
                })
                .into_any_element()
        });
        vec![
            card(t_, t("prefs.contrast.title"), None, row(contrasts)),
            card(t_, t("prefs.animations.title"), None, row(motion)),
            card(
                t_,
                format!("{}  {:.2} s", t("prefs.hover.title"), wait as f32 / 1000.),
                Some(t("prefs.hover.hint")),
                row(dwells),
            ),
            card(
                t_,
                None::<String>,
                Some(t("prefs.targets.hint")),
                checkbox(t_, "targets", t("prefs.targets.title"), targets)
                    .on_click(move |_, _, cx| super::set_theme(cx, |s| s.large_targets = !targets))
                    .into_any_element(),
            ),
            card(
                t_,
                None::<String>,
                Some(t("prefs.singleKeys.hint")),
                checkbox(t_, "single-keys", t("prefs.singleKeys.title"), single)
                    .on_click(move |_, _, cx| commands::set_single_keys(cx, !single))
                    .into_any_element(),
            ),
        ]
    }

    fn mcp(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let live = ["off", "read", "edit"]
            .into_iter()
            .enumerate()
            .map(|(i, id)| off(chip(t_, ("live", i), t(&format!("prefs.mcp.live.{id}")), i == 0)));
        let live_body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(row(live))
            .child(hint(t_, t("prefs.mcp.liveHint")))
            .child(hint(t_, t("prefs.mcp.liveNotYet")))
            .into_any_element();
        let status =
            text(t_, FS_SMALL).text_color(t_.text_dim).child(t("prefs.mcp.statusNotShared")).into_any_element();
        let connect = match mcp::server_path() {
            None => hint(t_, tr!("prefs.mcp.notFound", name = mcp::exe_name())),
            Some(server) => {
                let now = self.host;
                let hosts = Host::ALL.into_iter().map(|h| {
                    chip(t_, ("mcp-host", h as usize), t(&format!("prefs.mcp.host.{}", h.key())), h == now)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.host = h;
                            cx.notify();
                        }))
                        .into_any_element()
                });
                let snippet = mcp::setup(now, &server.to_string_lossy());
                let host_hint = match now {
                    Host::Other => t("prefs.mcp.hint.otherServer"),
                    h => t(&format!("prefs.mcp.hint.{}", h.key())),
                };
                let copied = snippet.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(S_2))
                    .child(row(hosts))
                    .child(hint(t_, host_hint))
                    .child(
                        div()
                            .p(px(S_2))
                            .rounded(px(R_MD))
                            .bg(t_.panel)
                            .border_1()
                            .border_color(t_.line)
                            .font_family(MONO_FONT)
                            .text_size(px(FS_SMALL))
                            .text_color(t_.text)
                            .child(snippet),
                    )
                    .child(div().flex().child(button(t_, "mcp-copy", t("prefs.mcp.copy"), false).on_click(
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                            overlay::toast(cx, Toast::info(t("prefs.mcp.copied")));
                        },
                    )))
                    .child(hint(t_, t("prefs.mcp.scopeServer")))
                    .into_any_element()
            }
        };
        vec![
            card(t_, t("prefs.mcp.live"), None, live_body),
            card(t_, t("prefs.mcp.status"), None, status),
            wide(card_body(t_, t("prefs.mcp.how"), None, connect)),
        ]
    }

    fn plugins(&self, t_: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(hint(t_, t("plugins.installedHint")))
            .child(crate::plugins::manager::list(t_, cx))
            .child(hint(t_, t("plugins.offKeepsData")))
            .into_any_element();
        vec![wide(card_body(t_, None::<String>, None, body))]
    }

    fn experimental(&self, t_: &Theme) -> Vec<AnyElement> {
        let body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(text(t_, FS_SMALL).text_color(t_.warn).child(t("prefs.experimental.warning")))
            .into_any_element();
        let mut cards = vec![wide(card_body(t_, None::<String>, None, body))];
        let widths = ["2048", "4096", "8192", "16384", "GPU maximum"]
            .into_iter()
            .enumerate()
            .map(|(i, w)| chip(t_, ("env-width", i), w.to_string(), i == 0).into_any_element());
        cards.push(wide(off(head_hint_card(
            t_,
            t("prefs.experimental.envWidth.title"),
            div().flex().flex_wrap().gap(px(S_1)).children(widths).into_any_element(),
            t("prefs.experimental.envWidth.hint"),
        ))));
        for (key, value, unit) in LIMITS.into_iter().chain([(TRIANGLES.0, TRIANGLES.1, true)]) {
            if key == "envWidth" {
                continue;
            }
            let field = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(
                    text(t_, FS_SMALL)
                        .w(px(96.))
                        .h(px(28.))
                        .px(px(S_2))
                        .flex()
                        .items_center()
                        .rounded(px(R_SM))
                        .border_1()
                        .border_color(t_.control_edge)
                        .bg(t_.field_bg)
                        .child(value.to_string()),
                )
                .when(unit && value != "Auto", |d| {
                    d.child(
                        text(t_, FS_SMALL).text_color(t_.text_mute).child(t(&format!("prefs.experimental.{key}.unit"))),
                    )
                });
            let h = format!(
                "{} {}",
                t(&format!("prefs.experimental.{key}.hint")),
                tr!("prefs.experimental.default", value = value)
            );
            cards.push(
                cell()
                    .child(off(head_hint_card(
                        t_,
                        t(&format!("prefs.experimental.{key}.title")),
                        field.into_any_element(),
                        h,
                    )))
                    .into_any_element(),
            );
        }
        cards.push(wide(off(div().flex().child(button(
            t_,
            "prefs-experimental-reset",
            t("prefs.experimental.reset"),
            false,
        )))));
        cards
    }
}

impl Render for PrefsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t_ = cx.theme().clone();
        let t_ = &t_;
        let mut context = KeyContext::default();
        context.add(MODAL);
        let cards = match self.page {
            Page::Appearance => self.appearance(t_, cx),
            Page::Viewport => self.viewport(t_, cx),
            Page::Navigation => self.navigation(t_),
            Page::Access => self.access(t_, cx),
            Page::Mcp => self.mcp(t_, cx),
            Page::Plugins => self.plugins(t_, cx),
            Page::Experimental => self.experimental(t_),
            Page::Shortcuts => Vec::new(),
        };
        let (wash, tint, edge) = (t_.hover_wash, t_.accent_tint, t_.accent_tint_2);
        let nav = Page::ALL.into_iter().enumerate().map(|(i, page)| {
            let on = page == self.page;
            let el = text(t_, 14.)
                .id(("tab", i))
                .px(px(S_3))
                .min_h(px(t_.hit(32.)))
                .flex()
                .items_center()
                .rounded(px(R_LG))
                .border_1()
                .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
                .text_color(if on { t_.accent_hot } else { t_.text_dim })
                .when(!on, |d| d.cursor_pointer())
                .child(page.label());
            // `.prefs-nav-btn`: the hover wash, and the accent tint with its edge on the open one.
            motion::hover(("tab-bg", i), el, move |d, m| {
                d.bg(mix(mix(Rgb::TRANSPARENT, wash, m.hover * (1. - m.on)), tint, m.on)).border_color(mix(
                    Rgb::TRANSPARENT,
                    edge,
                    m.on,
                ))
            })
            .on(on)
            .on_click(cx.listener(move |this, _, w, cx| {
                if page == Page::Shortcuts {
                    super::shortcuts::toggle(w, cx);
                    return;
                }
                this.page = page;
                cx.notify();
            }))
        });
        let close_tip: SharedString = t("common.close").into();
        let panel = solid_card(t_)
            .id("prefs")
            .track_focus(&self.focus)
            .key_context(context)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(960.))
            .h(px(680.))
            .max_w(relative(0.94))
            .max_h(relative(0.88))
            .bg(t_.panel)
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(S_4))
                    .py(px(S_3))
                    .border_b_1()
                    .border_color(t_.line)
                    .child(text(t_, FS_TITLE).flex_1().font_weight(W_SEMIBOLD).child(t("prefs.title")))
                    .child(
                        icon_button(t_, "prefs-close", "close", 28., 15., t_.text_mute)
                            .tooltip(move |window, cx| Tooltip::new(close_tip.clone()).build(window, cx))
                            .on_click(|_, w, cx| close(w, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("prefs-nav")
                            .w(px(190.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(S_1))
                            .px(px(S_3))
                            .py(px(S_4))
                            .border_r_1()
                            .border_color(t_.line)
                            .overflow_y_scroll()
                            .children(nav),
                    )
                    .child(
                        div()
                            .id("prefs-pane")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .p(px(S_5))
                            .flex()
                            .flex_col()
                            .gap(px(S_3))
                            .child(text(t_, FS_DISPLAY).font_weight(W_SEMIBOLD).child(self.page.label()))
                            .child(div().flex().flex_wrap().gap(px(S_3)).children(cards)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .px(px(S_4))
                    .py(px(S_3))
                    .border_t_1()
                    .border_color(t_.line)
                    .child(button(t_, "done", t("prefs.done"), true).on_click(|_, w, cx| close(w, cx))),
            );
        div()
            .id("prefs-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0., 0., 0., 0.45))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, cx| close(w, cx))
            .child(panel)
    }
}

/// FundaCAD 1's Navigation settings for the ring: the switch, and its mouse trigger while it is on.
fn radial_cards(t_: &Theme) -> Vec<AnyElement> {
    use super::radial::{self, Drag};
    let on = radial::on();
    let mut cards = vec![card(
        t_,
        None::<String>,
        Some(radial::HINT.to_string()),
        checkbox(t_, "radial", "Radial menu", on).on_click(move |_, _, cx| radial::set_on(!on, cx)).into_any_element(),
    )];
    if on {
        let now = radial::drag();
        let chips = Drag::ALL.into_iter().map(|d| {
            chip(t_, ("radial-drag", d as usize), d.label(), d == now)
                .on_click(move |_, _, cx| radial::set_drag(d, cx))
                .into_any_element()
        });
        let problem = radial::mouse_trigger(true, now).err();
        cards.push(card(t_, Some("Mouse trigger".to_string()), problem, row(chips)));
    }
    cards
}

fn row(items: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div().flex().flex_wrap().gap(px(S_1)).children(items).into_any_element()
}

fn hint(t_: &Theme, s: impl Into<SharedString>) -> AnyElement {
    text(t_, FS_SMALL).text_color(t_.text_mute).child(s.into()).into_any_element()
}

/// A control with nothing behind it in FundaCAD 2 yet: shown as FundaCAD 1 has it, dimmed and inert.
fn off(el: impl IntoElement) -> AnyElement {
    div().opacity(0.45).child(el).into_any_element()
}

/// `.pref-card` in `.prefs-grid`: half the pane, two to a row, the last one alone keeping its half.
fn cell() -> Div {
    div().flex_grow(1.).flex_basis(relative(0.45)).max_w(relative(0.5)).min_w_0()
}

/// `.pref-card.wide`: the whole row.
fn wide(el: AnyElement) -> AnyElement {
    div().w_full().flex_basis(relative(1.)).child(el).into_any_element()
}

/// `.pref-select`: the chosen value with a caret, opening its list.
fn select(t_: &Theme, id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    text(t_, FS_SMALL)
        .id(id)
        .h(px(t_.hit(28.)))
        .min_w(px(160.))
        .px(px(S_3))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(S_2))
        .rounded(px(R_SM))
        .border_1()
        .border_color(t_.control_edge)
        .bg(t_.field_bg)
        .cursor_pointer()
        .child(div().min_w_0().truncate().child(label.into()))
        .child(icon("caretDown", 10., t_.text_dim))
}

/// `.pref-head`: the title with its control beside it, then the body.
fn head_card(t_: &Theme, title: String, control: AnyElement, body: AnyElement) -> AnyElement {
    card_shell(t_)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(S_3))
                .child(text(t_, FS_BODY).font_weight(W_SEMIBOLD).child(title))
                .child(control),
        )
        .child(body)
        .into_any_element()
}

fn head_hint_card(t_: &Theme, title: String, control: AnyElement, hint_: impl Into<Option<String>>) -> AnyElement {
    let body = match hint_.into() {
        Some(h) => hint(t_, h),
        None => div().into_any_element(),
    };
    cell().child(head_card(t_, title, control, body)).into_any_element()
}

fn card_shell(t_: &Theme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .p(px(S_4))
        .rounded(px(8.))
        .border_1()
        .border_color(t_.line)
        .bg(t_.panel_2)
}

/// `.pref-card`.
fn card(t_: &Theme, title: impl Into<Option<String>>, hint_: Option<String>, control: AnyElement) -> AnyElement {
    cell().child(card_body(t_, title, hint_, control)).into_any_element()
}

fn card_body(t_: &Theme, title: impl Into<Option<String>>, hint_: Option<String>, control: AnyElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .p(px(S_4))
        .rounded(px(8.))
        .border_1()
        .border_color(t_.line)
        .bg(t_.panel_2)
        .when_some(title.into(), |d, title| d.child(text(t_, FS_BODY).font_weight(W_SEMIBOLD).child(title)))
        .child(control)
        .when_some(hint_, |d, h| d.child(hint(t_, h)))
        .into_any_element()
}

fn chip(t_: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Transition<Stateful<Div>> {
    let (hover, edge, accent, wash, hot, dim) =
        (t_.hover_wash, t_.control_edge, t_.accent, t_.accent_wash, t_.accent_hot, t_.text_dim);
    let id = id.into();
    let el = text(t_, FS_SMALL)
        .id(id.clone())
        .h(px(t_.hit(26.)))
        .px(px(S_3))
        .flex()
        .items_center()
        .rounded(px(R_SM))
        .border_1()
        .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
        .when(!on, |d| d.cursor_pointer())
        .child(label.into());
    // `.ui-segment`: background and colour on --t-fast, the hover wash only while not selected.
    motion::hover(id, el, move |d, m| {
        d.bg(mix(mix(Rgb::TRANSPARENT, hover, m.hover * (1. - m.on)), wash, m.on))
            .border_color(mix(edge, accent, m.on))
            .text_color(mix(dim, hot, m.on))
    })
    .on(on)
}

/// A themed checkbox with its label, the whole row toggling it.
pub(crate) fn checkbox(
    t_: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    checkbox_with(t_, id.into(), label.into(), on, false)
}

/// A checkbox with its label before the box.
pub(crate) fn checkbox_led(
    t_: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    checkbox_with(t_, id.into(), label.into(), on, true)
}

fn checkbox_with(t_: &Theme, id: ElementId, label: SharedString, on: bool, led: bool) -> Stateful<Div> {
    let (edge, accent, ink) = (t_.control_edge, t_.accent, t_.on_accent);
    let mark = div().size(px(16.)).flex_none().flex().items_center().justify_center().rounded(px(R_SM)).border_1();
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
        .when(led, |d| d.child(label.clone()))
        .child(mark)
        .when(!led, |d| d.child(label))
}

pub(super) fn button(
    t_: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Transition<Stateful<Div>> {
    let (rest, hover) = if primary { (t_.accent, t_.accent_hot) } else { (t_.raised_2, t_.raised_2) };
    let id = id.into();
    let el = text(t_, FS_BODY)
        .id(id.clone())
        .h(px(t_.hit(28.)))
        .px(px(S_4))
        .flex()
        .items_center()
        .rounded(px(R_MD))
        .font_weight(W_MEDIUM)
        .cursor_pointer()
        .when(primary, |d| d.text_color(t_.on_accent))
        .child(label.into());
    hover_bg(id, el, rest, hover)
}

/// Changes the render preferences the tracer backs on the open viewport, which saves them.
fn edit_trace(cx: &mut App, f: impl FnOnce(&mut TracePrefs)) {
    let Some(v) = crate::files::current(cx).map(|f| f.read(cx).viewport().clone()) else { return };
    v.update(cx, |v, cx| {
        let mut d = v.display().clone();
        f(&mut d.trace);
        v.set_display(d, cx);
    });
}
