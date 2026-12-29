//! FundaCAD.Gamepad: flies the view and runs commands from a game controller. The pad thread reads the controller only
//! while the plugin is on, and a frame loop on the UI turns its sticks into view motion and its presses into commands.

mod config;
mod reader;

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;

use std::sync::Arc;
use std::time::Instant;

use gpui::*;

use super::Native;
use crate::commands::Group;
use crate::i18n::{t, tr};
use crate::overlay::{self, MenuItem, MenuRow};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::text;
use crate::viewport::Viewport;
use config::{Config, Run, BINDABLE, KEY_CHOICES, LT, RT};

pub const ID: &str = "FundaCAD.Gamepad";
pub const SETTINGS_KEY: &str = "gamepad";

pub const NATIVE: Native = Native {
    manifest: include_str!("../../../../../plugins/FundaCAD.Gamepad/manifest.json"),
    install,
    settings: Some(section),
    reset: Some(|cx| set_config(cx, |c| *c = Config::default())),
};

struct State {
    cfg: Config,
    shared: reader::Handle,
    running: bool,
    wake: super::device_tick::Wake,
    prev: [bool; config::BUTTONS],
    name: Option<String>,
}

impl Global for State {}

fn config(cx: &App) -> Config {
    cx.try_global::<State>().map(|s| s.cfg.clone()).unwrap_or_default()
}

fn set_config(cx: &mut App, f: impl FnOnce(&mut Config)) {
    let mut cfg = config(cx);
    f(&mut cfg);
    crate::settings::set(cx, SETTINGS_KEY, &cfg.to_value());
    if cx.has_global::<State>() {
        cx.global_mut::<State>().cfg = cfg;
    }
    cx.refresh_windows();
}

fn install(viewport: &Entity<Viewport>, _window: &mut Window, cx: &mut App) -> AnyView {
    let stored: Option<serde_json::Value> = crate::settings::get(cx, SETTINGS_KEY);
    let (wake, woken) = super::device_tick::wake_pair();
    cx.set_global(State {
        cfg: Config::parse(stored.as_ref()),
        shared: Arc::default(),
        running: false,
        wake,
        prev: [false; config::BUTTONS],
        name: None,
    });
    let vp = viewport.downgrade();
    super::device_tick::run(cx, woken, move |last, cx| tick(&vp, last, cx));
    cx.new(|_| Empty).into()
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Whether the sticks or triggers are moving the view, None once the view is gone.
fn tick(vp: &WeakEntity<Viewport>, last: &mut Instant, cx: &mut App) -> Option<bool> {
    let now = Instant::now();
    let dt = now.duration_since(*last).as_secs_f32().min(0.05);
    *last = now;
    let on = super::enabled(cx, ID);
    if !cx.has_global::<State>() {
        return Some(false);
    }
    let state = cx.global_mut::<State>();
    if on != state.running {
        state.running = on;
        if on {
            reader::start(state.shared.clone(), state.wake.clone());
        } else {
            reader::stop();
            *reader::lock(&state.shared) = Default::default();
        }
    }
    let pad = if on {
        let mut shared = reader::lock(&state.shared);
        let pad = shared.clone();
        shared.tapped = Default::default();
        pad
    } else {
        Default::default()
    };
    let renamed = pad.name != state.name;
    state.name.clone_from(&pad.name);
    let presses: Vec<usize> =
        config::taps(&state.prev, &pad.down, &pad.tapped).into_iter().filter(|&i| i != LT && i != RT).collect();
    state.prev = pad.down;
    let nudge = config::frame(pad.axes, pad.triggers, dt, &state.cfg);
    let runs: Vec<String> = presses.iter().map(|&i| state.cfg.binding(i).to_string()).collect();
    if renamed {
        cx.refresh_windows();
    }
    let Some(vp) = vp.upgrade() else { return None };
    // gilrs hears the pad while another app has focus, FundaCAD 1's webview did not.
    let focused = cx.active_window().and_then(|w| w.update(cx, |_, w, _| w.is_window_active()).ok()).unwrap_or(false);
    if pad.name.is_none() || !focused {
        return Some(false);
    }
    vp.update(cx, |v, cx| v.device_nudge(nudge, cx));
    for b in runs {
        run(&b, cx);
    }
    Some(!nudge.is_zero())
}

fn run(binding: &str, cx: &mut App) {
    let Some(window) = cx.active_window() else { return };
    let _ = window.update(cx, |_, window, cx| match config::run_of(binding) {
        Run::Nothing => {}
        Run::Command(id) => crate::commands::run(id, window, cx),
        Run::Key { key, ctrl, shift } => {
            let modifiers = Modifiers {
                control: ctrl && !cfg!(target_os = "macos"),
                platform: ctrl && cfg!(target_os = "macos"),
                shift,
                ..Default::default()
            };
            window.dispatch_keystroke(Keystroke { modifiers, key, key_char: None }, cx);
        }
    });
}

fn binding_label(b: &str, cx: &App) -> SharedString {
    if b.is_empty() {
        return t("gamepad.option.nothing").into();
    }
    if b == config::CURSOR {
        return t("gamepad.option.cursor").into();
    }
    if let Some((_, key)) = KEY_CHOICES.iter().find(|(v, _)| *v == b) {
        return if key.contains('.') { t(key).into() } else { (*key).into() };
    }
    crate::commands::label(cx, b)
}

fn button_name(i: usize) -> String {
    match config::button_label(i) {
        (key, true) => t(key),
        (name, false) => name.to_string(),
    }
}

/// The choices of a button: nothing, a key, or any command the palette offers, by menu.
fn choices(i: usize, cx: &App) -> Vec<MenuRow> {
    let set = |b: &'static str| {
        move |_: &mut Window, cx: &mut App| {
            set_config(cx, |c| {
                c.buttons.insert(i, b.to_string());
            })
        }
    };
    let mut rows = vec![MenuRow::Item(MenuItem::call(t("gamepad.option.nothing"), set("")))];
    let keys = KEY_CHOICES
        .iter()
        .map(|(v, key)| {
            let label: SharedString = if key.contains('.') { t(key).into() } else { (*key).into() };
            MenuRow::Item(MenuItem::call(label, set(v)))
        })
        .collect();
    rows.push(MenuRow::Submenu { label: t("gamepad.option.keys").into(), rows: keys });
    let all = crate::commands::available(cx);
    for g in [Group::File, Group::Edit, Group::View, Group::Go, Group::Tools, Group::Sketch, Group::Help] {
        let items: Vec<MenuRow> = all
            .iter()
            .filter(|c| c.group == g)
            .map(|c| {
                let id = c.id;
                MenuRow::Item(MenuItem::call(c.label.clone(), move |_, cx| {
                    set_config(cx, |c| {
                        c.buttons.insert(i, id.to_string());
                    })
                }))
            })
            .collect();
        if !items.is_empty() {
            rows.push(MenuRow::Submenu { label: g.label(), rows: items });
        }
    }
    rows
}

fn group(t_: &Theme, title: String, body: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(title))
        .children(body)
        .into_any_element()
}

fn caption(t_: &Theme, s: String) -> AnyElement {
    text(t_, FS_MICRO).text_color(t_.text_mute).child(s).into_any_element()
}

struct Speed {
    id: &'static str,
    label: &'static str,
    hint: &'static str,
    max: f32,
    step: f32,
    get: fn(&Config) -> f32,
    set: fn(&mut Config, f32),
}

const SPEEDS: [Speed; 4] = [
    Speed {
        id: "pad-pan",
        label: "gamepad.setting.panSpeed",
        hint: "gamepad.setting.panSpeedHint",
        max: 20.,
        step: 0.1,
        get: |c| c.pan_sens,
        set: |c, v| c.pan_sens = v,
    },
    Speed {
        id: "pad-orbit",
        label: "gamepad.setting.rotateSpeed",
        hint: "gamepad.setting.rotateSpeedHint",
        max: 20.,
        step: 0.1,
        get: |c| c.orbit_sens,
        set: |c, v| c.orbit_sens = v,
    },
    Speed {
        id: "pad-zoom",
        label: "gamepad.setting.zoomSpeed",
        hint: "gamepad.setting.zoomSpeedHint",
        max: 20.,
        step: 0.1,
        get: |c| c.zoom_sens,
        set: |c, v| c.zoom_sens = v,
    },
    Speed {
        id: "pad-deadzone",
        label: "gamepad.setting.deadzone",
        hint: "gamepad.setting.deadzoneHint",
        max: 0.9,
        step: 0.01,
        get: |c| c.deadzone,
        set: |c, v| c.deadzone = v,
    },
];

fn speed(t_: &Theme, s: &'static Speed, cfg: &Config) -> AnyElement {
    use crate::shell::render_dock::{slider_frac, slider_value};
    let now = (s.get)(cfg);
    let on_set: std::rc::Rc<dyn Fn(f32, &mut App)> =
        std::rc::Rc::new(move |f, cx| set_config(cx, |c| (s.set)(c, slider_value(0.0, s.max, s.step, f))));
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(text(t_, FS_SMALL).w(px(130.)).child(t(s.label)))
                .child(div().flex_1().child(crate::prefs::key_slider(
                    t_,
                    s.id,
                    slider_frac(0.0, s.max, now),
                    s.step / s.max,
                    on_set,
                )))
                .child(text(t_, FS_MICRO).w(px(44.)).text_color(t_.text_dim).child(format!("{now:.2}"))),
        )
        .child(caption(t_, t(s.hint)))
        .into_any_element()
}

/// Under the plugin's row in Preferences, Plugins: the controller seen, the stick speeds and the button bindings.
fn section(t_: &Theme, cx: &App) -> AnyElement {
    let cfg = config(cx);
    let seen = cx.try_global::<State>().and_then(|s| s.name.clone());
    let status = match seen {
        Some(name) => tr!("gamepad.pad.reading", name = name),
        None => t("gamepad.pad.none"),
    };
    let pad = group(
        t_,
        t("gamepad.pad.controller"),
        [text(t_, FS_SMALL).child(status).into_any_element(), caption(t_, t("gamepad.pad.usage"))],
    );
    let mut sticks: Vec<AnyElement> = SPEEDS.iter().map(|s| speed(t_, s, &cfg)).collect();
    for (id, key, on, flip) in [
        (
            "pad-invert-x",
            "gamepad.setting.invertX",
            cfg.invert_orbit_x,
            (|c: &mut Config| c.invert_orbit_x ^= true) as fn(&mut Config),
        ),
        ("pad-invert-y", "gamepad.setting.invertY", cfg.invert_orbit_y, |c: &mut Config| c.invert_orbit_y ^= true),
    ] {
        sticks.push(
            crate::prefs::checkbox(t_, id, t(key), on)
                .on_click(move |_, _, cx| set_config(cx, flip))
                .into_any_element(),
        );
    }
    let sticks = group(t_, t("gamepad.group.sticks"), sticks);
    let rows = BINDABLE.map(|i| {
        let pick = div()
            .id(("pad-bind", i))
            .px(px(S_2))
            .py(px(2.))
            .rounded(px(crate::theme::R_SM))
            .squircle()
            .border_1()
            .border_color(t_.line)
            .cursor_pointer()
            .child(text(t_, FS_SMALL).child(binding_label(cfg.binding(i), cx)))
            .on_click(move |e, w, cx| {
                let rows = choices(i, cx);
                overlay::open_menu(w, cx, e.position(), rows);
            });
        let pick = crate::ui::reach::reached(("pad-bind", i), pick);
        div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(text(t_, FS_SMALL).w(px(130.)).child(button_name(i)))
            .child(pick)
            .into_any_element()
    });
    let buttons = group(t_, t("gamepad.pad.buttons"), rows);
    div().flex().flex_col().gap(px(S_2 * 2.)).child(pad).child(sticks).child(buttons).into_any_element()
}
