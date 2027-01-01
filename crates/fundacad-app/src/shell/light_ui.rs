//! Scene lights in the shell: the Insert commands and the selected light's card (type, color, power, size).

#[cfg(test)]
#[path = "light_ui_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::Input;

use super::prop_ui::coordinate;
use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{t as tx, Label};
use crate::motion::{hover_wash, Wash};
use crate::overlay::{toast, Toast};
use crate::theme::{
    Theme, FLOAT_CHIP_RADIUS, FLOAT_TILE_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_LG, S_1, S_2, S_3, W_SEMIBOLD,
};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::toggle::{Switch, SwitchKind};
use crate::ui::{chip, compact, icon, text, Control as _};
use crate::viewport::lights::{Kind, Light};
use crate::viewport::Viewport;

const INSERT: [(&str, Kind); 4] = [
    ("insert-light-point", Kind::Point),
    ("insert-light-spot", Kind::Spot),
    ("insert-light-area", Kind::Area),
    ("insert-light-sun", Kind::Sun),
];

pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    for (id, kind) in INSERT {
        let v = viewport.downgrade();
        register(cx, id, Label::Key(kind.name_key()), Group::Tools, move |_, cx| {
            let _ = v.update(cx, |v, cx| v.insert_light(kind, cx));
        });
    }
}

fn field_key(id: &str, what: &str) -> String {
    format!("li:{id}:{what}")
}

/// The fields a kind of light shows, by name.
pub(super) fn fields_of(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Point => &["color", "power", "radius"],
        Kind::Spot => &["color", "power", "radius", "cone", "blend"],
        Kind::Area => &["color", "power", "width", "height"],
        Kind::Sun => &["color", "power", "angle"],
    }
}

fn label_key(kind: Kind, what: &str) -> &'static str {
    match what {
        "color" => "light.color",
        "power" if kind.is_strength() => "light.strength",
        "power" => "light.power",
        "radius" => "light.radius",
        "cone" => "light.cone",
        "blend" => "light.blend",
        "width" => "light.width",
        "height" => "light.height",
        _ => "light.angle",
    }
}

fn unit_of(kind: Kind, what: &str) -> &'static str {
    match what {
        "power" if kind.is_strength() => "W/m²",
        "power" => "W",
        "radius" | "width" | "height" => "mm",
        "cone" | "angle" => "°",
        "blend" => "%",
        _ => "",
    }
}

/// What a light's field shows.
pub(super) fn text_of(l: &Light, what: &str) -> String {
    let n = super::history::format_value;
    match what {
        "color" => format!("#{:06x}", l.color & 0xffffff),
        "power" => n(l.power),
        "radius" => n(l.radius),
        "cone" => n(l.spot_angle),
        "blend" => n((l.spot_blend * 100.0 * 100.0).round() / 100.0),
        "width" => n(l.size[0]),
        "height" => n(l.size[1]),
        _ => n(l.angle),
    }
}

pub(super) fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

/// Sets `what` from typed text, None when it is not a usable value.
pub(super) fn apply(l: &Light, what: &str, typed: &str) -> Option<Light> {
    let mut l = l.clone();
    if what == "color" {
        l.color = parse_hex(typed)?;
        return Some(l);
    }
    let v = crate::document::parse_value(typed).filter(|v| v.is_finite())?;
    match what {
        "power" if v >= 0.0 => l.power = v,
        "radius" if v >= 0.0 => l.radius = v,
        "cone" if (1.0..=180.0).contains(&v) => l.spot_angle = v,
        "blend" if (0.0..=100.0).contains(&v) => l.spot_blend = v / 100.0,
        "width" if v > 0.0 => l.size[0] = v,
        "height" if v > 0.0 => l.size[1] = v,
        "angle" if (0.0..=180.0).contains(&v) => l.angle = v,
        _ => return None,
    }
    Some(l)
}

const PLACES: [&str; 6] = ["position0", "position1", "position2", "target0", "target1", "target2"];

fn place_of<'a>(l: &'a mut Light, what: &str) -> Option<&'a mut f64> {
    let (row, axis) = what.split_at_checked(what.len().checked_sub(1)?)?;
    let all = match row {
        "position" => Some(&mut l.position),
        "target" => l.target.as_mut(),
        _ => None,
    };
    all?.get_mut(axis.parse::<usize>().ok()?)
}

fn place_text(l: &Light, what: &str) -> Option<String> {
    place_of(&mut l.clone(), what).map(|v| super::history::format_value((*v * 1e3).round() / 1e3 + 0.0))
}

/// `l` with a coordinate of where it stands or of what it aims at from typed text, still aimed, or why it cannot be.
fn place(l: &Light, what: &str, typed: &str, centre: [f64; 3]) -> Result<Light, String> {
    let v = coordinate(typed)?;
    let mut next = l.clone();
    if let Some(at) = place_of(&mut next, what) {
        *at = v;
    }
    Ok(next.moved(next.position, centre))
}

/// The irradiance in W/m² a light gives at `d_mm`.
fn irradiance(kind: Kind, power: f64, d_mm: f64) -> f64 {
    let d = (d_mm * 0.001).max(1e-3);
    match kind {
        Kind::Point | Kind::Spot => power / (4.0 * std::f64::consts::PI * d * d),
        Kind::Area => power / (std::f64::consts::PI * d * d),
        Kind::Sun => power,
    }
}

fn power_for(kind: Kind, e: f64, d_mm: f64) -> f64 {
    let d = (d_mm * 0.001).max(1e-3);
    let p = match kind {
        Kind::Point | Kind::Spot => e * 4.0 * std::f64::consts::PI * d * d,
        Kind::Area => e * std::f64::consts::PI * d * d,
        Kind::Sun => e,
    };
    (p * 1000.0).round() / 1000.0
}

/// `l` as another kind, as bright on the model at `centre` as it was.
pub(super) fn retype(l: &Light, kind: Kind, centre: [f64; 3]) -> Light {
    let d = (0..3).map(|k| (l.position[k] - centre[k]).powi(2)).sum::<f64>().sqrt();
    let mut n = l.clone();
    n.kind = kind;
    n.power = power_for(kind, irradiance(l.kind, l.power, d), d);
    // A point light moves without turning, so its direction is from before.
    match l.kind {
        Kind::Point => n.moved(n.position, centre),
        _ => n,
    }
}

pub(super) fn card_row(t: &Theme, label: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .min_h(px(compact::press(26.)))
        .child(text(t, FS_SMALL).w(px(72.)).flex_none().text_color(t.text_dim).child(label))
}

impl Shell {
    fn selected_light(&self, cx: &App) -> Option<Light> {
        let v = self.viewport.read(cx);
        let id = v.selected_light()?;
        crate::viewport::lights::lights(v.doc()).into_iter().find(|l| l.id == id)
    }

    /// The middle of the model, which a light without a spot of its own aims at.
    fn light_centre(&self, cx: &App) -> [f64; 3] {
        self.viewport.read(cx).model_centre().0.to_array().map(f64::from)
    }

    fn light_texts(&self, cx: &App) -> Vec<(String, String)> {
        let Some(l) = self.selected_light(cx) else { return Vec::new() };
        let typed = fields_of(l.kind).iter().filter(|w| **w != "color");
        let places = PLACES.iter().filter_map(|w| Some((field_key(&l.id, w), place_text(&l, w)?)));
        typed.map(|w| (field_key(&l.id, w), text_of(&l, w))).chain(places).collect()
    }

    pub(super) fn ensure_light_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.light_texts(cx);
        self.keep_card_fields("li:", &texts, window, cx);
    }

    /// Applies a typed value of the selected light, true when `key` is a light field.
    pub(super) fn light_commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(rest) = key.strip_prefix("li:") else { return false };
        let Some((id, what)) = rest.rsplit_once(':') else { return true };
        let Some(l) = self.selected_light(cx).filter(|l| l.id == id) else { return true };
        let typed = self.fields.get(key).map(|f| f.input.read(cx).value().to_string()).unwrap_or_default();
        if let Some(had) = place_text(&l, what) {
            if had != typed.trim() {
                let centre = self.light_centre(cx);
                match place(&l, what, &typed, centre) {
                    Ok(next) => self.viewport.update(cx, |v, cx| {
                        v.edit_light(id, None, t_edit(), move |l| *l = next.clone(), cx);
                    }),
                    Err(why) => toast(cx, Toast::warning(why)),
                }
            }
            let shown = self.selected_light(cx).and_then(|l| place_text(&l, what)).unwrap_or(had);
            if let Some(field) = self.fields.get(key) {
                field.input.update(cx, |i, cx| i.set_value(shown, window, cx));
            }
            return true;
        }
        if text_of(&l, what) != typed.trim() {
            if apply(&l, what, &typed).is_some() {
                let what_owned = what.to_string();
                self.viewport.update(cx, |v, cx| {
                    v.edit_light(
                        id,
                        None,
                        tx("light.edit"),
                        move |l| *l = apply(l, &what_owned, &typed).unwrap_or_else(|| l.clone()),
                        cx,
                    )
                });
            }
        }
        let shown = self.selected_light(cx).filter(|l| l.id == id).map_or(String::new(), |l| text_of(&l, what));
        if let Some(field) = self.fields.get(key) {
            field.input.update(cx, |i, cx| i.set_value(shown, window, cx));
        }
        true
    }

    fn light_field(&self, t: &Theme, label: String, key: &str, unit: &str) -> Div {
        card_row(t, label).child(self.card_box(t, key, unit, unit))
    }

    /// A value box of the light's or the prop's card, with `mark` at its end.
    pub(super) fn card_box(&self, t: &Theme, key: &str, unit: &str, mark: &str) -> Div {
        let input = self.fields.get(key).map(|f| f.input.clone());
        div()
            .flex_1()
            .min_w_0()
            .h(px(compact::press(26.)))
            .px(px(S_2))
            .flex()
            .items_center()
            .gap(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .border_1()
            .border_color(t.field_edge)
            .children(input.map(|i| {
                super::numpad::bind(div(), &i, super::numpad::kind(unit)).flex_1().min_w_0().child(
                    Input::new(&i)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_SMALL))
                        .p_0(),
                )
            }))
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_mute).child(mark.to_string()))
    }

    /// The light's colour as the kit's swatch and picker, its hex beside it.
    fn light_colour(&self, t: &Theme, l: &Light) -> Div {
        let (vp, id) = (self.viewport.clone(), l.id.clone());
        let picker = ColourPicker::new(SharedString::from(format!("light-colour-{}", l.id)), l.color & 0xffffff)
            .on_change(move |rgb, done, cx| {
                let id = id.clone();
                vp.update(cx, |v, cx| {
                    v.edit_light(&id, Some(format!("light:{id}:color")), t_edit(), move |l| l.color = rgb, cx);
                    if done {
                        v.close_step();
                    }
                });
            });
        let hex = text(t, FS_MICRO).text_color(t.text_mute).child(text_of(l, "color"));
        card_row(t, tx("light.color")).child(div().flex().items_center().gap(px(S_2)).child(picker).child(hex))
    }

    fn reflections_row(&self, t: &Theme, l: &Light) -> Div {
        let (vp, id, on) = (self.viewport.clone(), l.id.clone(), l.in_reflections);
        let flip = Switch::new("light-reflections", on).kind(SwitchKind::Param).on_click(move |_, _, cx| {
            vp.update(cx, |v, cx| v.edit_light(&id, None, t_edit(), move |l| l.in_reflections = !on, cx))
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .min_h(px(compact::press(26.)))
            .child(text(t, FS_SMALL).min_w_0().text_color(t.text_dim).child(tx("light.reflections")))
            .child(div().flex_none().debug_selector(|| "light-reflections".into()).child(flip))
    }

    fn kind_chips(&self, t: &Theme, l: &Light, cx: &mut Context<Self>) -> Div {
        let chips = Kind::ALL.into_iter().map(|kind| {
            let on = kind == l.kind;
            let id = l.id.clone();
            let glyph = match kind {
                Kind::Point => "lightPoint",
                Kind::Spot => "lightSpot",
                Kind::Area => "lightArea",
                Kind::Sun => "lightSun",
            };
            let tile = div().id(SharedString::from(format!("light-kind-{}", kind.key())));
            hover_wash(SharedString::from(format!("light-kind-wash-{}", kind.key())), tile, Wash::bg(t.hover_wash))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .when(on, |d| d.bg(t.accent_wash))
                .child(icon(glyph, crate::ui::tokens::ROW_ICON, if on { t.accent } else { t.text_dim }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if on {
                        return;
                    }
                    let id = id.clone();
                    this.viewport.update(cx, |v, cx| {
                        let centre = v.model_centre().0.to_array().map(f64::from);
                        v.edit_light(&id, None, t_edit(), move |l| *l = retype(l, kind, centre), cx)
                    });
                }))
        });
        card_row(t, t_kind()).child(div().flex().gap(px(S_1)).children(chips))
    }

    /// Whether the light aims at the model or at a spot of its own.
    fn aim_row(&self, t: &Theme, l: &Light, cx: &mut Context<Self>) -> Div {
        let chips = [("model", "light.aim.model"), ("point", "light.aim.point")].map(|(what, label)| {
            let on = (what == "point") == l.target.is_some();
            let id = l.id.clone();
            super::render_dock::chip(t, format!("light-aim-{what}"), tx(label), on, true).on_click(cx.listener(
                move |this, _, _, cx| {
                    if on {
                        return;
                    }
                    let (id, centre) = (id.clone(), this.light_centre(cx));
                    this.viewport.update(cx, |v, cx| {
                        let aim = move |l: &mut Light| {
                            *l = match l.target {
                                Some(_) => l.aimed(None, centre),
                                None => l.aimed(Some(l.aims_at(centre)), centre),
                            }
                        };
                        v.edit_light(&id, None, t_edit(), aim, cx)
                    });
                },
            ))
        });
        card_row(t, tx("light.aim")).child(div().flex().gap(px(S_1)).children(chips))
    }

    /// The card of what is selected beside the model, its name and the button that closes it.
    pub(super) fn stage_card(
        &self,
        t: &Theme,
        id: &'static str,
        name: String,
        close: fn(&mut Viewport, &mut Context<Viewport>),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).min_w_0().truncate().child(name))
            .child(
                hover_wash(
                    SharedString::from(format!("{id}-close-wash")),
                    div().id(SharedString::from(format!("{id}-close"))),
                    Wash::bg(t.hover_wash),
                )
                .size(px(24.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(FLOAT_TILE_RADIUS))
                .squircle()
                .cursor_pointer()
                .child(icon("close", 14., t.text_mute))
                .on_click(cx.listener(move |this, _, _, cx| this.viewport.update(cx, |v, cx| close(v, cx)))),
            );
        chip(t)
            .id(id)
            .w(px(compact::card_w(super::layout::width(super::layout::Part::Items))))
            .flex_none()
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(6.))
            .squircle()
            .occlude()
            .child(title)
    }

    pub(super) fn light_card(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let l = self.selected_light(cx)?;
        let name = if l.name.is_empty() { t_name(l.kind) } else { l.name.clone() };
        let close = |v: &mut Viewport, cx: &mut Context<Viewport>| v.select_light(None, cx);
        let mut card = self.stage_card(t, "light-card", name, close, cx).child(self.kind_chips(t, &l, cx));
        for what in fields_of(l.kind) {
            if *what == "color" {
                card = card.child(self.light_colour(t, &l));
                continue;
            }
            card = card.child(self.light_field(
                t,
                tx(label_key(l.kind, what)),
                &field_key(&l.id, what),
                unit_of(l.kind, what),
            ));
        }
        card = card.children(self.xyz_rows(t, tx("field.position"), "mm", |k| field_key(&l.id, PLACES[k])));
        if l.aims() {
            card = card.child(self.aim_row(t, &l, cx));
            if l.target.is_some() {
                card =
                    card.children(self.xyz_rows(t, tx("light.aim.point"), "mm", |k| field_key(&l.id, PLACES[3 + k])));
            }
        }
        card = card.child(self.reflections_row(t, &l));
        Some(crate::motion::glass_in("light-card-in", card).into_any_element())
    }
}

fn t_edit() -> String {
    tx("light.edit")
}

fn t_kind() -> String {
    tx("light.kind")
}

fn t_name(kind: Kind) -> String {
    tx(kind.name_key())
}
