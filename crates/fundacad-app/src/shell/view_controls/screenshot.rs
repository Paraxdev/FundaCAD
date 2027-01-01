//! The Screenshot button's options: the size, what the picture leaves out, and the presets a person names.

#[cfg(test)]
#[path = "screenshot_tests.rs"]
mod tests;

use std::time::Instant;

use gpui::*;
use serde::{Deserialize, Serialize};

use super::widgets::{choice, note, rule, section, toggle, wide};
use super::{capture, Pop};
use crate::i18n::tr;
use crate::settings;
use crate::shell::rail::model::HOLD;
use crate::shell::render_dock::shot_size_text;
use crate::shell::Shell;
use crate::theme::{Theme, FS_SMALL, S_1, S_2};
use crate::ui::controls::Segmented;
use crate::ui::field::{Check, Field};
use crate::ui::icon_button::IconButton;
use crate::ui::look::Control as _;
use crate::ui::text;

const OPTIONS_KEY: &str = "screenshot.options";
const PRESETS_KEY: &str = "screenshot.presets";
pub(super) const WIDTH: &str = "shot:width";
pub(in crate::shell) const NAME: &str = "shot:name";
const TIMES: [u8; 3] = [1, 2, 4];
const MIN_WIDTH: u32 = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::shell) struct Options {
    /// Times the view's own size, None for `width`.
    pub times: Option<u8>,
    pub width: u32,
    pub transparent: bool,
    pub ground: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { times: Some(1), width: 1920, transparent: false, ground: true }
    }
}

impl Options {
    fn hint(&self) -> String {
        let size = self.times.map_or_else(|| format!("{} px", self.width), |n| format!("{n}×"));
        let clear = self.transparent.then(|| tr!("viewControls.screenshot.isTransparent"));
        let bare = (!self.ground).then(|| tr!("viewControls.screenshot.noGround"));
        [Some(size), clear, bare].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Preset {
    pub name: String,
    #[serde(flatten)]
    pub options: Options,
}

#[derive(Debug, Default)]
pub(super) struct State {
    hold: Option<Task<()>>,
    /// The press under way has opened the options, so its release is no click.
    held: bool,
    /// Save preset was pressed with no name typed.
    unnamed: bool,
}

pub(super) fn options() -> Options {
    settings::read(OPTIONS_KEY).unwrap_or_default()
}

pub(super) fn presets() -> Vec<Preset> {
    settings::read(PRESETS_KEY).unwrap_or_default()
}

/// The typed width in pixels, or why it cannot be one.
pub(super) fn width_of(typed: &str, max: u32) -> Result<u32, String> {
    let width = typed.trim().parse().ok().filter(|w| (MIN_WIDTH..=max).contains(w));
    width.ok_or_else(|| tr!("viewControls.screenshot.widthRange", min = MIN_WIDTH.to_string(), max = max.to_string()))
}

/// The name a new preset gets, or why it cannot have it.
pub(super) fn name_of(typed: &str, presets: &[Preset]) -> Result<String, String> {
    let name = typed.trim();
    if name.is_empty() {
        return Err(tr!("viewControls.screenshot.nameNeeded"));
    }
    match presets.iter().find(|p| p.name.to_lowercase() == name.to_lowercase()) {
        Some(taken) => Err(tr!("viewControls.screenshot.nameTaken", name = taken.name.clone())),
        None => Ok(name.to_string()),
    }
}

impl Shell {
    pub(super) fn screenshot_button(&self, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let lit = self.view_ctl.saving.get() || self.view_ctl.is_open(Pop::Screenshot);
        super::column_button(t, "camera", tr!("viewControls.screenshot.tip"), lit)
            .debug_selector(|| "vc-screenshot".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let hold = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(HOLD).await;
                        let _ = this.update(cx, |s, cx| {
                            s.view_ctl.shot.held = true;
                            s.view_ctl.open = Some(Pop::Screenshot);
                            cx.notify();
                        });
                    });
                    (this.view_ctl.shot.hold, this.view_ctl.shot.held) = (Some(hold), false);
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.view_ctl.shot.hold = None))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.view_ctl.toggle(Pop::Screenshot, Instant::now());
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.view_ctl.shot.hold = None;
                if !std::mem::take(&mut this.view_ctl.shot.held) {
                    capture::screenshot(&this.viewport, this.view_ctl.saving.clone(), None, window, cx);
                }
            }))
    }

    /// The width and the preset's name are typed while the options are open, and start anew the next time.
    pub(in crate::shell) fn ensure_screenshot_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.view_ctl.is_open(Pop::Screenshot) {
            self.fields.retain(|k, _| !k.starts_with("shot:"));
            self.view_ctl.shot.unnamed = false;
            return;
        }
        self.field(WIDTH, &options().width.to_string(), window, cx);
        if !self.fields.contains_key(NAME) {
            let name = self.field(NAME, "", window, cx);
            name.update(cx, |i, cx| i.set_placeholder(tr!("viewControls.screenshot.presetName"), window, cx));
        }
    }

    /// Keeps the typed width when it can be one, true when `key` is a field of the options.
    pub(in crate::shell) fn screenshot_commit(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if key == WIDTH {
            if let Ok(width) = self.shot_width(cx) {
                settings::write(OPTIONS_KEY, &Options { width, ..options() });
            }
        }
        key == WIDTH || key == NAME
    }

    fn shot_text(&self, key: &str, cx: &App) -> String {
        self.fields.get(key).map(|f| f.input.read(cx).value().to_string()).unwrap_or_default()
    }

    fn shot_field(&self, id: &'static str, key: &str, wrong: bool) -> Field {
        let field = Field::number(id).check(if wrong { Check::Error } else { Check::Fine });
        match self.fields.get(key) {
            Some(f) => field.input(f.input.clone()),
            None => field,
        }
    }

    fn shot_width(&self, cx: &App) -> Result<u32, String> {
        let (max, _) = self.viewport.read(cx).still_size(f32::MAX).unwrap_or_default();
        width_of(&self.shot_text(WIDTH, cx), max.max(MIN_WIDTH))
    }

    fn shot_scale(&self, o: &Options, window: &Window, cx: &App) -> Result<f32, String> {
        match o.times {
            Some(n) => Ok(f32::from(n) * window.scale_factor()),
            None => Ok(self.shot_width(cx)? as f32 / self.viewport.read(cx).view_size().x.max(1.)),
        }
    }

    fn set_shot(&mut self, f: impl FnOnce(&mut Options), cx: &mut Context<Self>) {
        let mut o = options();
        f(&mut o);
        settings::write(OPTIONS_KEY, &o);
        cx.notify();
    }

    fn save_screenshot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let o = options();
        let Ok(scale) = self.shot_scale(&o, window, cx) else { return };
        self.screenshot_commit(WIDTH, cx);
        self.view_ctl.open = None;
        capture::screenshot(&self.viewport, self.view_ctl.saving.clone(), Some((scale, o)), window, cx);
        cx.notify();
    }

    pub(in crate::shell) fn add_shot_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let mut all = presets();
        let mut options = options();
        let Ok(name) = name_of(&self.shot_text(NAME, cx), &all) else {
            self.view_ctl.shot.unnamed = true;
            return;
        };
        if options.times.is_none() {
            let Ok(width) = self.shot_width(cx) else { return };
            options.width = width;
        }
        all.push(Preset { name, options });
        settings::write(PRESETS_KEY, &all);
        self.view_ctl.shot.unnamed = false;
        self.set_shot_text(NAME, "", window, cx);
    }

    fn set_shot_text(&mut self, key: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.fields.get(key) {
            f.input.update(cx, |i, cx| i.set_value(to.to_string(), window, cx));
        }
    }

    pub(super) fn screenshot_rows(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let o = options();
        let scale = self.shot_scale(&o, window, cx);
        let typed = o.times.is_none();
        let size = TIMES
            .iter()
            .fold(Segmented::new("shot-size", o.times.map_or("width".to_string(), |n| n.to_string())), |s, n| {
                s.option(n.to_string(), format!("{n}×"))
            })
            .option("width", tr!("field.width"))
            .full_width()
            .on_change({
                let me = cx.entity();
                move |id, _, cx| me.update(cx, |s, cx| s.set_shot(|o| o.times = id.parse().ok(), cx))
            });
        let mut rows = vec![section(t, &tr!("field.size")), inset(div().flex_1().flex().flex_col().child(size))];
        if typed {
            rows.push(inset(self.shot_field("shot-width", WIDTH, scale.is_err()).unit("px")));
        }
        rows.push(match &scale {
            Ok(k) => {
                let px = self.viewport.read(cx).still_size(*k).unwrap_or_default();
                note(t, tr!("viewControls.screenshot.pixels", size = shot_size_text(px)))
            }
            Err(why) => problem(t, why),
        });
        rows.push(rule(t));
        rows.push(
            toggle(t, "shot-transparent", tr!("viewControls.screenshot.transparent"), o.transparent, true)
                .on_click(cx.listener(|this, _, _, cx| this.set_shot(|o| o.transparent = !o.transparent, cx)))
                .into_any_element(),
        );
        rows.push(
            toggle(t, "shot-ground", tr!("viewControls.screenshot.ground"), o.ground, true)
                .on_click(cx.listener(|this, _, _, cx| this.set_shot(|o| o.ground = !o.ground, cx)))
                .into_any_element(),
        );
        rows.push(div().h(px(S_1)).into_any_element());
        let save = wide(t, "shot-save", Some("camera"), &tr!("viewControls.screenshot.save"), false);
        rows.push(match scale.is_ok() && !self.view_ctl.saving.get() {
            true => {
                save.on_click(cx.listener(|this, _, window, cx| this.save_screenshot(window, cx))).into_any_element()
            }
            false => save.opacity(0.45).cursor_default().into_any_element(),
        });
        rows.push(rule(t));
        rows.push(section(t, &tr!("viewControls.screenshot.presets")));
        let all = presets();
        rows.extend(all.iter().enumerate().map(|(i, p)| self.preset_row(t, i, p, p.options == o, cx)));
        let name = self.shot_text(NAME, cx);
        let bad = name_of(&name, &all).err().filter(|_| !name.trim().is_empty() || self.view_ctl.shot.unnamed);
        rows.push(inset(self.shot_field("shot-name", NAME, bad.is_some())));
        rows.extend(bad.map(|why| problem(t, &why)));
        rows.push(
            wide(t, "shot-preset-save", None, &tr!("viewControls.screenshot.presetSave"), true)
                .on_click(cx.listener(|this, _, window, cx| this.add_shot_preset(window, cx)))
                .into_any_element(),
        );
        rows
    }

    fn preset_row(&self, t: &Theme, i: usize, p: &Preset, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let options = p.options.clone();
        let row = choice(t, ("shot-preset", i), None, &p.name, Some(&p.options.hint()), on, true).on_click(
            cx.listener(move |this, _, window, cx| {
                this.set_shot_text(WIDTH, &options.width.to_string(), window, cx);
                this.set_shot(|o| *o = options.clone(), cx);
            }),
        );
        let name = p.name.clone();
        let me = cx.entity();
        let drop = IconButton::new(("shot-preset-delete", i), "trash")
            .card()
            .title(tr!("viewControls.screenshot.presetDelete"))
            .on_click(move |_, _, cx| {
                me.update(cx, |_, cx| {
                    let mut all = presets();
                    all.retain(|p| p.name != name);
                    settings::write(PRESETS_KEY, &all);
                    cx.notify();
                })
            });
        let row = div().flex_1().min_w_0().child(row);
        div().flex().items_center().gap(px(S_1)).child(row).child(drop).into_any_element()
    }
}

pub(super) fn inset(el: impl IntoElement) -> AnyElement {
    div().flex().px(px(S_2)).py(px(S_1)).child(el).into_any_element()
}

pub(super) fn problem(t: &Theme, why: &str) -> AnyElement {
    text(t, FS_SMALL).px(px(S_2)).pb(px(S_1)).text_color(t.error).child(why.to_string()).into_any_element()
}
