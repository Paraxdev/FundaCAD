//! The Funda theme, FundaCAD 1's _tokens.scss, _contrast.scss and theme.ts in Rust. `init` once at startup and read
//! `cx.theme()` in render, a change goes through `update`, which resolves the theme again and redraws every window.
//! While the choice is System a root view keeps the `follow_system` subscription, so an OS switch comes through too.
//! `kit` carries the result onto the gpui-kit controls.

pub mod color;
pub mod custom;
pub mod fonts;
pub mod kit;
pub mod palette;
pub mod retired;
pub mod shortfall;
pub mod tokens;

use std::sync::Arc;
use std::{ops::Deref, time::Duration};

use gpui::{point, px, App, BoxShadow, Context, Global, SharedString, Subscription, Window, WindowAppearance};

pub use color::Rgb;
pub use palette::{Mode, Palette};
pub use tokens::*;

pub const SYSTEM_ID: &str = "system";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[allow(dead_code)]
pub enum Contrast {
    /// More while the OS asks for contrast, else Standard.
    #[default]
    System,
    Standard,
    More,
    Maximum,
}

impl Contrast {
    pub fn under(self, os: OsAppearance) -> Self {
        match self {
            Contrast::System if os.contrast => Contrast::More,
            Contrast::System => Contrast::Standard,
            set => set,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// A shipped or uploaded palette id, or SYSTEM_ID.
    pub choice: String,
    pub contrast: Contrast,
    pub motion: bool,
    pub large_targets: bool,
    /// The viewport blurs what lies under the glass panels, off in Potato.
    pub glass: bool,
    /// Opaque panels instead of glass, which More and Maximum contrast imply.
    pub solid: bool,
    /// The person's own accent, None for the theme's.
    pub accent: Option<u32>,
    /// The person's own color for what is picked in the 3D view, None for the theme's.
    pub select: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            choice: SYSTEM_ID.into(),
            contrast: Contrast::System,
            motion: true,
            large_targets: false,
            glass: true,
            solid: false,
            accent: None,
            select: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OsAppearance {
    pub dark: bool,
    /// An OS high contrast mode. GPUI does not report it, `read_os_contrast` asks the platform.
    pub contrast: bool,
}

impl OsAppearance {
    fn from_window(a: WindowAppearance, contrast: bool) -> Self {
        Self { dark: matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark), contrast }
    }

    /// The shipped palette System stands for.
    pub fn palette_id(self) -> &'static str {
        match (self.contrast, self.dark) {
            (true, true) => palette::HIGH_CONTRAST_DARK_ID,
            (true, false) => palette::HIGH_CONTRAST_LIGHT_ID,
            (false, true) => palette::NOIR_ID,
            (false, false) => palette::LIGHT_ID,
        }
    }
}

/// An uploaded palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
    pub id: String,
    pub label: String,
    pub mode: Mode,
    pub palette: Palette,
}

#[allow(dead_code)]
pub struct Entry {
    pub id: SharedString,
    pub label: SharedString,
    pub mode: Mode,
    pub custom: bool,
}

/// Every colour a view reads, finished: the palette after the Contrast setting, plus what the SCSS derives from it
/// with color-mix. Palette tokens read straight through, as in `theme.text`.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Theme {
    /// The palette in use, System already resolved.
    pub id: SharedString,
    pub mode: Mode,
    palette: Palette,
    pub text_faint: Rgb,
    pub control_edge: Rgb,
    /// A field's outline at rest, drawn only where the theme or the Contrast setting asks for more contrast.
    pub field_edge: Rgb,
    pub accent_wash: Rgb,
    pub float_bg: Rgb,
    pub float_bg_solid: Rgb,
    pub float_tile_bg: Rgb,
    pub float_chip_bg: Rgb,
    pub field_bg: Rgb,
    pub check_off: Rgb,
    pub hover_wash: Rgb,
    /// A dialog's scrim over its blurred backdrop.
    #[allow(dead_code)]
    pub scrim: Rgb,
    /// A dialog's scrim where there is no blur to set the app behind apart.
    pub scrim_flat: Rgb,
    pub shadow_2: Vec<BoxShadow>,
    pub shadow_3: Vec<BoxShadow>,
    pub shadow_pill: Vec<BoxShadow>,
    pub float_shadow: Vec<BoxShadow>,
    pub focus_ring_width: f32,
    pub hit_min: f32,
    pub motion: bool,
}

impl Deref for Theme {
    type Target = Palette;
    fn deref(&self) -> &Palette {
        &self.palette
    }
}

/// A CSS box-shadow. GPUI's blur_radius is the Gaussian sigma, CSS blur is two sigma.
fn shadow(x: f32, y: f32, blur: f32, spread: f32, c: Rgb) -> BoxShadow {
    BoxShadow {
        color: c.into(),
        offset: point(px(x), px(y)),
        blur_radius: px(blur / 2.),
        spread_radius: px(spread),
        inset: false,
    }
}

fn apply_contrast(p: &mut Palette, c: Contrast) {
    match c {
        Contrast::System | Contrast::Standard => {}
        Contrast::More => {
            p.text_mute = p.text_dim;
            p.control_edge = Some(p.text_dim);
        }
        Contrast::Maximum => {
            p.text_dim = p.text;
            p.text_mute = p.text;
            p.line_strong = p.text;
            p.control_edge = Some(p.text);
        }
    }
}

/// How far a chosen accent is lifted for its hot shade, toward white on dark and black on light, as Noir's own.
const HOT: f32 = 0.3;

/// `p` in the accent `chosen`. One too close to the panels is taken lighter on dark and darker on light until it
/// stands clear of them and its label reads.
fn with_accent(p: &mut Palette, id: &str, mode: Mode, chosen: Rgb) {
    let high = [palette::HIGH_CONTRAST_DARK_ID, palette::HIGH_CONTRAST_LIGHT_ID].contains(&id);
    let (edge, text) = if high { (4.5, 7.) } else { (3., 4.5) };
    let away = if mode == Mode::Dark { Rgb::WHITE } else { Rgb::BLACK };
    let label = |c: Rgb| if Rgb::WHITE.contrast(c) > Rgb::BLACK.contrast(c) { Rgb::WHITE } else { Rgb::BLACK };
    let surfaces = [p.panel, p.panel_2, p.raised, p.raised_2].map(|s| s.over(p.bg.opaque()));
    let reads = |c: &Rgb| surfaces.iter().all(|s| c.contrast(*s) >= edge) && label(*c).contrast(*c) >= text;
    let accent = (0..=50).map(|i| away.mix(i as f32 / 50., chosen)).find(reads).unwrap_or(away);
    p.accent = accent;
    p.accent_hot = away.mix(HOT, accent);
    p.accent_tint = accent.fade(0.14);
    p.accent_tint_2 = accent.fade(0.24);
    p.on_accent = label(accent);
}

impl Theme {
    /// `s` with its contrast already resolved by [`Contrast::under`].
    fn resolve(id: &str, mode: Mode, mut p: Palette, s: &Settings) -> Self {
        apply_contrast(&mut p, s.contrast);
        let text_faint = p.text_faint.unwrap_or(p.text_mute.mix(0.7, p.panel));
        let accent_wash = p.accent.fade(0.2);
        let scrim = Rgb::rgba(5, 4, 9, 0.35);
        let scrim_flat = Rgb::rgba(5, 4, 9, 0.6);
        let focus_ring_width = if s.contrast == Contrast::Standard { 2. } else { 3. };
        let hit_min = if s.large_targets { HIT_MIN_LARGE } else { HIT_MIN };
        let base = |control_edge: Rgb| Theme {
            id: SharedString::from(id.to_string()),
            mode,
            palette: p,
            text_faint,
            control_edge: p.control_edge.unwrap_or(control_edge),
            field_edge: p.control_edge.unwrap_or(Rgb::TRANSPARENT),
            accent_wash,
            float_bg: Rgb::TRANSPARENT,
            float_bg_solid: Rgb::TRANSPARENT,
            float_tile_bg: Rgb::TRANSPARENT,
            float_chip_bg: Rgb::TRANSPARENT,
            field_bg: Rgb::TRANSPARENT,
            check_off: Rgb::TRANSPARENT,
            hover_wash: Rgb::TRANSPARENT,
            scrim,
            scrim_flat,
            shadow_2: vec![],
            shadow_3: vec![],
            shadow_pill: vec![],
            float_shadow: vec![],
            focus_ring_width,
            hit_min,
            motion: s.motion,
        };
        let theme = match mode {
            Mode::Dark => {
                let float_bg = p.panel.fade(0.72);
                let slab = |o: f32, a: f32| vec![shadow(o, o, 0., 0., Rgb::rgba(0, 0, 0, a))];
                Theme {
                    float_bg,
                    float_bg_solid: p.panel.fade(0.92),
                    float_tile_bg: Rgb::WHITE.mix(0.05, float_bg),
                    float_chip_bg: Rgb::WHITE.mix(0.10, float_bg),
                    field_bg: Rgb::rgba(0, 0, 0, 0.3),
                    check_off: Rgb::rgba(0, 0, 0, 0.45),
                    hover_wash: Rgb::rgba(255, 255, 255, 0.07),
                    shadow_2: slab(4., 0.85),
                    shadow_3: slab(6., 0.9),
                    shadow_pill: slab(4., 0.85),
                    float_shadow: vec![
                        shadow(0., 2., 5., 0., Rgb::rgba(0, 0, 0, 0.32)),
                        shadow(0., 16., 34., -14., Rgb::rgba(0, 0, 0, 0.62)),
                    ],
                    ..base(p.text.fade(0.5))
                }
            }
            // A black offset slab reads as a hole on paper, so light inks soft shadows in the text colour.
            Mode::Light => {
                let float_bg_solid = p.raised.mix(0.7, p.bg);
                let ink = |a: f32| p.text.fade(a);
                let shadow_2 = vec![shadow(0., 2., 6., 0., ink(0.16)), shadow(0., 14., 30., -12., ink(0.40))];
                Theme {
                    float_bg: float_bg_solid.fade(0.97),
                    float_bg_solid,
                    float_tile_bg: p.raised.mix(0.7, p.panel),
                    float_chip_bg: p.panel.mix(0.9, p.raised),
                    field_bg: p.text.mix(0.11, float_bg_solid),
                    check_off: ink(0.24),
                    hover_wash: ink(0.06),
                    shadow_pill: shadow_2.clone(),
                    shadow_2,
                    shadow_3: vec![shadow(0., 2., 8., 0., ink(0.18)), shadow(0., 24., 48., -16., ink(0.45))],
                    float_shadow: vec![shadow(0., 1., 3., 0., ink(0.16)), shadow(0., 12., 28., -10., ink(0.42))],
                    ..base(p.text.fade(0.68))
                }
            }
        };
        theme.solid_without_blur(s)
    }

    /// FundaCAD 1's `html.no-glass-blur`, on in Potato and with Solid panels, which More and Maximum contrast imply:
    /// with nothing blurred behind it a panel fills solid, and what is drawn from its fill follows.
    fn solid_without_blur(mut self, s: &Settings) -> Self {
        if s.glass && !s.solid && s.contrast == Contrast::Standard {
            return self;
        }
        let p = self.palette;
        self.float_bg = p.panel;
        self.float_bg_solid = p.panel;
        match self.mode {
            Mode::Dark => {
                self.float_tile_bg = Rgb::WHITE.mix(0.05, p.panel);
                self.float_chip_bg = Rgb::WHITE.mix(0.10, p.panel);
            }
            Mode::Light => self.field_bg = p.text.mix(0.11, p.panel),
        }
        self
    }

    /// A control size or hit area, lifted to the minimum hit area, which Larger click targets raises.
    pub fn hit(&self, base: f32) -> f32 {
        crate::ui::compact::press(base.max(self.hit_min))
    }

    /// A transition length, near zero with motion off.
    #[allow(dead_code)]
    pub fn duration(&self, d: Duration) -> Duration {
        if self.motion {
            d
        } else {
            Duration::from_micros(10)
        }
    }
}

#[derive(Clone)]
pub struct ThemeState {
    settings: Settings,
    os: OsAppearance,
    custom: Vec<Custom>,
    /// Shared, so a render can hold the theme across `&mut cx` calls without copying its shadow lists.
    theme: Arc<Theme>,
}

impl Global for ThemeState {}

/// An upload cannot take the id of System, a shipped palette or an earlier upload, which it would shadow in the
/// Theme select.
fn sanitize(custom: Vec<Custom>) -> Vec<Custom> {
    let mut seen = std::collections::HashSet::new();
    custom
        .into_iter()
        .filter(|c| {
            let ok = c.id != SYSTEM_ID && palette::shipped(&c.id).is_none() && seen.insert(c.id.clone());
            if !ok {
                log::warn!("dropped the uploaded palette {:?}, its id is taken", c.id);
            }
            ok
        })
        .collect()
}

impl ThemeState {
    fn new(settings: Settings, os: OsAppearance, custom: Vec<Custom>) -> Self {
        let custom = sanitize(custom);
        let theme = Arc::new(Self::build(&settings, os, &custom));
        crate::ui::set_icon_accent(theme.accent, theme.on_accent);
        Self { settings, os, custom, theme }
    }

    pub(crate) fn build(s: &Settings, os: OsAppearance, custom: &[Custom]) -> Theme {
        let s = &Settings { contrast: s.contrast.under(os), ..s.clone() };
        let c = Self::colored(s, os, custom);
        Theme::resolve(&c.id, c.mode, c.palette, s)
    }

    /// The palette `s` picks with the person's own colors on it, before the Contrast setting.
    fn colored(s: &Settings, os: OsAppearance, custom: &[Custom]) -> Custom {
        let id = if s.choice == SYSTEM_ID { os.palette_id() } else { s.choice.as_str() };
        let shipped = |sh: &palette::Shipped| Custom {
            id: sh.id.into(),
            label: sh.label.into(),
            mode: sh.mode,
            palette: sh.palette,
        };
        let mut c = palette::shipped(id)
            .map(shipped)
            .or_else(|| custom.iter().find(|c| c.id == id).cloned())
            // An id that no longer exists (an uploaded palette since removed) falls back to System.
            .unwrap_or_else(|| shipped(palette::shipped(os.palette_id()).expect("System is a shipped palette")));
        if let Some(own) = s.accent {
            with_accent(&mut c.palette, &c.id, c.mode, Rgb::hex(own));
        }
        c.palette.select = s.select.map(Rgb::hex).or(c.palette.select);
        c
    }

    /// The theme in use as a theme file holds it, the person's own colors in it.
    pub fn exported(&self) -> Custom {
        Self::colored(&self.settings, self.os, &self.custom)
    }

    /// The palette in use without the person's own colors.
    pub fn plain(&self) -> Palette {
        let s = Settings { accent: None, select: None, ..self.settings.clone() };
        Self::colored(&s, self.os, &self.custom).palette
    }

    /// The state after `f`, or None when `f` changed nothing.
    fn edited(&self, f: impl FnOnce(&mut Settings, &mut Vec<Custom>)) -> Option<Self> {
        let (mut settings, mut custom) = (self.settings.clone(), self.custom.clone());
        f(&mut settings, &mut custom);
        let custom = sanitize(custom);
        (settings != self.settings || custom != self.custom).then(|| Self::new(settings, self.os, custom))
    }

    /// The state under another OS appearance, or None when it is the same one.
    fn with_os(&self, os: OsAppearance) -> Option<Self> {
        (os != self.os).then(|| Self::new(self.settings.clone(), os, self.custom.clone()))
    }

    pub fn theme(&self) -> &Arc<Theme> {
        &self.theme
    }

    /// Whether the OS asks for more contrast right now.
    pub fn os_contrast(&self) -> bool {
        self.os.contrast
    }

    /// The contrast in use, System already resolved.
    pub fn contrast(&self) -> Contrast {
        self.settings.contrast.under(self.os)
    }

    #[allow(dead_code)]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    #[allow(dead_code)]
    pub fn custom(&self) -> &[Custom] {
        &self.custom
    }

    /// System, then the shipped palettes, then the uploaded ones, as the Theme select lists them.
    #[allow(dead_code)]
    pub fn entries(&self) -> Vec<Entry> {
        let sys_mode = palette::shipped(self.os.palette_id()).map(|s| s.mode).unwrap_or(Mode::Dark);
        let mut out = vec![Entry { id: SYSTEM_ID.into(), label: "System".into(), mode: sys_mode, custom: false }];
        out.extend(palette::SHIPPED.iter().map(|s| Entry {
            id: s.id.into(),
            label: s.label.into(),
            mode: s.mode,
            custom: false,
        }));
        out.extend(self.custom.iter().map(|c| Entry {
            id: c.id.clone().into(),
            label: c.label.clone().into(),
            mode: c.mode,
            custom: true,
        }));
        out
    }
}

pub trait ActiveTheme {
    fn theme(&self) -> &Arc<Theme>;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Arc<Theme> {
        &self.global::<ThemeState>().theme
    }
}

/// Bundled fonts in, theme global set. Persisted settings and uploads come from the app's settings store.
pub fn init(settings: Settings, custom: Vec<Custom>, cx: &mut App) {
    fonts::register(cx);
    let os = OsAppearance::from_window(cx.window_appearance(), read_os_contrast());
    cx.set_global(ThemeState::new(settings, os, custom));
    sync_window_chrome(cx);
}

pub fn state(cx: &App) -> &ThemeState {
    cx.global::<ThemeState>()
}

/// Change the settings or the uploaded palettes, then redraw every window in the new theme.
#[allow(dead_code)]
pub fn update(cx: &mut App, f: impl FnOnce(&mut Settings, &mut Vec<Custom>)) {
    let Some(next) = state(cx).edited(f) else { return };
    cx.set_global(next);
    sync_window_chrome(cx);
    cx.refresh_windows();
}

fn set_os(os: OsAppearance, cx: &mut App) {
    let Some(next) = state(cx).with_os(os) else { return };
    let follows = next.settings.choice == SYSTEM_ID || next.settings.contrast == Contrast::System;
    cx.set_global(next);
    if follows {
        cx.refresh_windows();
    }
}

/// Whether Windows High Contrast is on, which System answers with a high contrast palette.
#[cfg(windows)]
pub fn read_os_contrast() -> bool {
    use windows::Win32::UI::{
        Accessibility::HIGHCONTRASTW,
        WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS},
    };
    let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut HIGHCONTRASTW as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && high_contrast_on(hc.dwFlags.0)
}

#[cfg(not(windows))]
pub fn read_os_contrast() -> bool {
    false
}

/// Whether the OS asks for less motion, `prefers-reduced-motion: reduce`, which Windows reports as client area
/// animations being off.
#[cfg(windows)]
pub fn read_os_reduces_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut animate: i32 = 1;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut animate as *mut i32 as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && animate == 0
}

#[cfg(not(windows))]
pub fn read_os_reduces_motion() -> bool {
    false
}

/// HCF_HIGHCONTRASTON in a HIGHCONTRAST's dwFlags.
fn high_contrast_on(flags: u32) -> bool {
    flags & 1 != 0
}

fn refresh_os(window: &Window, cx: &mut App) {
    set_os(OsAppearance::from_window(window.appearance(), read_os_contrast()), cx);
}

/// Keep this while the window lives, so System follows the OS from light to dark and back, and into High Contrast.
/// GPUI sends no message for High Contrast itself, so it is read again on an appearance change and whenever the
/// window is activated, which covers a switch made in Settings or by the Alt+Shift+PrintScreen shortcut.
pub fn follow_system<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    let appearance = cx.observe_window_appearance(window, |_, window, cx| refresh_os(window, cx));
    let activation = cx.observe_window_activation(window, |_, window, cx| refresh_os(window, cx));
    Subscription::new(move || drop((appearance, activation)))
}

/// The native window frame (macOS) follows a fixed palette's mode, and the OS while System is chosen.
fn sync_window_chrome(cx: &mut App) {
    let st = state(cx);
    let forced = (st.settings.choice != SYSTEM_ID).then(|| match st.theme.mode {
        Mode::Dark => WindowAppearance::Dark,
        Mode::Light => WindowAppearance::Light,
    });
    cx.set_window_appearance(forced);
    // Animations off in Preferences is GPUI's reduce motion, which snaps every animation to its end.
    let still = !st.theme.motion;
    cx.set_reduce_motion(still);
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
