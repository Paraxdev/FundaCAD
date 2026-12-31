//! How the person arranged the workspace: the one model every panel reads its place from. What differs from the
//! default is saved with the settings, never with a document, and read back field by field.

mod edge;
mod host;
mod saved;
#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
#[cfg(test)]
mod zoom_tests;

use std::cell::{Cell, RefCell};

use gpui::*;
#[cfg(feature = "shot")]
use serde_json::json;
use serde_json::{Map, Value};

pub(super) use edge::{cancel, listen};
pub(crate) use edge::{edge, Edge};
pub(super) use host::{column, floats, ghost, measure_stage, rail_grip, Shown};
pub(crate) use host::{fitted, frame, handle};
pub(super) use saved::{install, Dialog};
pub(crate) use saved::{menu_rows, KEY as SAVED_KEY};

use crate::settings;
use crate::theme::{FLOAT_GAP, RAIL_TILE};
use crate::ui::tokens::RAIL_BAR;

const KEY: &str = "shell.layout";
/// What stays free between the panels at both sides, the tool rail and the view controls counted in.
const MIDDLE: f32 = 640.;
/// With less than this between them, Items and History open one at a time.
const LEAST_VIEW: f32 = 360.;
/// The narrowest column the size of the panels leaves room for at both sides.
const LEAST_DOCKED: f32 = 240.;
/// The lowest a floating panel gets.
const LEAST_H: f32 = 160.;
/// Further out than any screen reaches.
const FAR: f32 = 20_000.;
/// Panels nobody moved stand under those somebody did.
const HOME_ORDER: u8 = 100;
/// The rail with its labels beside a column, and the view controls.
const RAIL_ROOM: f32 = 180.;
const CONTROLS_ROOM: f32 = 60.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Items,
    History,
    /// The sketch palette, which takes History's place.
    Sketch,
    Render,
    Parameters,
    Stress,
    Plugins,
}

/// A part of the workspace with a size of its own, on top of the interface size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Area {
    Rail,
    Panels,
    Values,
}

impl Area {
    pub(crate) const ALL: [Area; 3] = [Area::Rail, Area::Panels, Area::Values];

    fn key(self) -> &'static str {
        ["rail", "panels", "values"][self as usize]
    }
}

pub(crate) const SCALES: [u32; 8] = [75, 90, 100, 110, 125, 150, 175, 200];

struct Spec {
    key: &'static str,
    label: &'static str,
    width: f32,
    least: f32,
    most: f32,
}

impl Part {
    pub(super) const ALL: [Part; 7] =
        [Part::Items, Part::History, Part::Sketch, Part::Render, Part::Parameters, Part::Stress, Part::Plugins];

    fn spec(self) -> Spec {
        let of = |key, label, width, least, most| Spec { key, label, width, least, most };
        match self {
            Part::Items => of("items", "items.title", super::items::WIDTH, 220., 560.),
            Part::History => of("history", "history.title", super::history::WIDTH, 230., 560.),
            Part::Sketch => of("sketch", "sketchPalette.title", super::sketch::WIDTH, 240., 560.),
            Part::Render => of("render", "layout.part.render", super::render_dock::DOCK_W, 280., 640.),
            Part::Parameters => of("parameters", "tool.parameters", super::params::place::MAX_W, 360., 1200.),
            Part::Stress => of("stress", "stress.frame.title", super::stress::PANEL_W, 300., 640.),
            Part::Plugins => of("plugins", "layout.part.plugin", crate::ui::tokens::PLUGIN_PANEL_W, 300., 800.),
        }
    }

    pub(super) fn key(self) -> &'static str {
        self.spec().key
    }

    pub(super) fn name(self) -> String {
        crate::i18n::t(self.spec().label)
    }

    pub(crate) fn default_width(self) -> f32 {
        self.spec().width
    }

    /// The panel whose place this one takes, as the sketch palette takes History's.
    fn seat(self) -> Part {
        if self == Part::Sketch {
            Part::History
        } else {
            self
        }
    }

    /// Where it stands by default, None for a panel that finds its own place over the view.
    fn home(self) -> Option<Place> {
        match self {
            Part::Items => Some(Place::Left),
            Part::History | Part::Sketch | Part::Render => Some(Place::Right),
            Part::Parameters | Part::Stress | Part::Plugins => None,
        }
    }

    /// The width it has in a column as long as nobody sets one, a wide panel starts narrower there than on its own.
    fn docked_width(self) -> f32 {
        match self {
            Part::Parameters => 440.,
            Part::Stress | Part::Plugins => self.spec().width.min(360.),
            _ => self.spec().width,
        }
    }

    /// Always as tall as it can be, the others as tall as what they hold.
    fn fills(self) -> bool {
        self == Part::Items
    }
}

/// Where a panel stands: in the column at a side, or over the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Left,
    Right,
    Float,
}

impl Place {
    const ALL: [(Place, &'static str); 3] = [(Place::Left, "left"), (Place::Right, "right"), (Place::Float, "float")];

    fn key(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RailAt {
    #[default]
    Left,
    Right,
    Top,
}

impl RailAt {
    pub(super) const ALL: [(RailAt, &'static str); 3] =
        [(RailAt::Left, "left"), (RailAt::Right, "right"), (RailAt::Top, "top")];
}

/// What differs from a panel's default, None for what does not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spot {
    width: Option<f32>,
    /// Of a floating panel, one without a height is as tall as what it holds.
    height: Option<f32>,
    place: Option<Place>,
    /// Counts from the top of its column.
    order: Option<u8>,
    /// A floating panel's top left corner in the stage.
    at: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Layout {
    spots: [Spot; 7],
    rail: RailAt,
    /// The size of each area where it is not 1.
    scale: [Option<f32>; 3],
}

impl Layout {
    /// A field that does not read is left at its default, the others still count.
    fn read(saved: &Value) -> Self {
        let mut l = Self::default();
        for part in Part::ALL {
            let spec = part.spec();
            let Some(saved) = saved.get(spec.key) else { continue };
            let number = |v: &Value| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
            let spot = &mut l.spots[part as usize];
            let width = saved.get("width").and_then(number);
            spot.width = width.map(|w| w.clamp(spec.least, spec.most)).filter(|w| *w != spec.width);
            if part.seat() != part {
                continue;
            }
            spot.height = saved.get("height").and_then(number).map(|h| h.clamp(LEAST_H, FAR));
            let place = saved.get("place").and_then(Value::as_str);
            let place = place.and_then(|p| Place::ALL.iter().find(|(_, key)| *key == p)).map(|(place, _)| *place);
            spot.place = place.filter(|p| Some(*p) != part.home());
            spot.order = saved.get("order").and_then(Value::as_u64).and_then(|o| u8::try_from(o).ok());
            spot.at = saved.get("at").and_then(Value::as_array).and_then(|at| {
                let [x, y] = at.as_slice() else { return None };
                Some((number(x)?.clamp(0., FAR), number(y)?.clamp(0., FAR)))
            });
        }
        let rail = saved.get("rail").and_then(Value::as_str);
        l.rail =
            rail.and_then(|r| RailAt::ALL.iter().find(|(_, key)| *key == r)).map(|(at, _)| *at).unwrap_or_default();
        for area in Area::ALL {
            let scale = saved.get("scale").and_then(|s| s.get(area.key())).and_then(Value::as_f64);
            l.set_scale(area, scale.map_or(1., |s| s as f32));
        }
        l
    }

    fn write(&self) -> Value {
        let mut out = Map::new();
        for part in Part::ALL {
            let mut spot = Map::new();
            let Spot { width, height, place, order, at } = self.spots[part as usize];
            let fields = [
                ("width", width.map(Value::from)),
                ("height", height.map(Value::from)),
                ("place", place.map(|p| p.key().into())),
                ("order", order.map(Value::from)),
                ("at", at.map(|(x, y)| vec![x, y].into())),
            ];
            spot.extend(fields.into_iter().filter_map(|(key, v)| Some((key.into(), v?))));
            if !spot.is_empty() {
                out.insert(part.key().into(), spot.into());
            }
        }
        if self.rail != RailAt::default() {
            out.insert("rail".into(), RailAt::ALL[self.rail as usize].1.into());
        }
        let scales = Area::ALL.into_iter().filter_map(|a| Some((a.key().to_string(), self.scale[a as usize]?.into())));
        let scales: Map<String, Value> = scales.collect();
        if !scales.is_empty() {
            out.insert("scale".into(), scales.into());
        }
        out.into()
    }

    fn set_scale(&mut self, area: Area, scale: f32) {
        let [least, .., most] = SCALES.map(|s| s as f32 / 100.);
        self.scale[area as usize] = Some(scale.clamp(least, most)).filter(|s| s.is_finite() && *s != 1.);
    }

    fn set_width(&mut self, part: Part, width: f32) {
        let spec = part.spec();
        let width = width.round().clamp(spec.least, spec.most);
        self.spots[part as usize].width = (width != spec.width).then_some(width);
    }

    fn spot(&self, part: Part) -> &Spot {
        &self.spots[part.seat() as usize]
    }

    fn spot_mut(&mut self, part: Part) -> &mut Spot {
        &mut self.spots[part.seat() as usize]
    }

    fn place(&self, part: Part) -> Option<Place> {
        self.spot(part).place.or(part.home())
    }

    fn rank(&self, part: Part) -> (u8, u8) {
        let home = part.seat() as u8;
        (self.spot(part).order.unwrap_or(HOME_ORDER + home), home)
    }

    /// The panels at `side` from the top, `with` those that are shown.
    fn at_side(&self, side: Place, with: impl Fn(Part) -> bool) -> Vec<Part> {
        let mut parts: Vec<Part> =
            Part::ALL.into_iter().filter(|p| *p != Part::Render && with(*p) && self.place(*p) == Some(side)).collect();
        parts.sort_by_key(|p| self.rank(*p));
        parts
    }

    /// Puts `part` at `side`, `index` panels of those shown there above it.
    fn dock(&mut self, part: Part, side: Place, index: usize) {
        self.spot_mut(part).place = (part.home() != Some(side)).then_some(side);
        if part == Part::Render {
            return;
        }
        let mut column = self.at_side(side, |p| p.seat() != part.seat() && shown(p));
        column.insert(index.min(column.len()), part);
        let hidden = self.at_side(side, |p| p == p.seat() && column.iter().all(|c| c.seat() != p));
        column.extend(hidden);
        for (i, p) in column.iter().enumerate() {
            self.spot_mut(*p).order = Some(i as u8);
        }
        self.tidy();
    }

    /// Forgets the order in a column that stands as it would without one.
    fn tidy(&mut self) {
        for side in [Place::Left, Place::Right] {
            let column = self.at_side(side, |p| p == p.seat());
            if column.is_sorted_by_key(|p| *p as u8) {
                column.iter().for_each(|p| self.spot_mut(*p).order = None);
            }
        }
    }

    fn float(&mut self, part: Part, at: Option<(f32, f32)>) {
        let spot = self.spot_mut(part);
        (spot.place, spot.order, spot.at) = (Some(Place::Float), None, at.map(|(x, y)| (x.round(), y.round())));
        self.tidy();
    }

    /// Back to where `part` stands by default, its size stays.
    fn send_home(&mut self, part: Part) {
        let spot = self.spot_mut(part);
        (spot.place, spot.order, spot.at) = (None, None, None);
        self.tidy();
    }
}

thread_local! {
    /// What is being dragged, not saved before it is let go.
    static LIVE: Cell<Option<Layout>> = const { Cell::new(None) };
    static SAVED: RefCell<Option<(u64, Layout)>> = const { RefCell::new(None) };
    static WINDOW_W: Cell<f32> = const { Cell::new(0.) };
    static NARROW: Cell<bool> = const { Cell::new(false) };
    static SHOWN: Cell<Shown> = const { Cell::new(Shown::REST) };
    /// Something covers the whole stage, a plugin's page or Home.
    static COVERED: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

/// The size picked for `area`, in percent.
pub(crate) fn scale(area: Area) -> u32 {
    (now().scale[area as usize].unwrap_or(1.) * 100.).round() as u32
}

pub(crate) fn set_scale(area: Area, percent: u32) {
    change(|l| l.set_scale(area, percent as f32 / 100.));
}

/// How much larger than the window's pixels those of `area` are. Panels at both sides that would leave no view between
/// them stay smaller than picked. A phone has its own layout.
///
/// Note: a panel's own sizes count in the pixels of its area, what the panels take off the stage in the window's.
pub(crate) fn zoom(area: Area) -> f32 {
    let Some(scale) = now().scale[area as usize].filter(|_| !crate::ui::compact::on()) else { return 1. };
    if area != Area::Panels {
        return scale;
    }
    let docks = [Part::Items, Part::History].map(|p| p.spec().least.max(LEAST_DOCKED));
    let render = if shown(Part::Render) { Part::Render.spec().width } else { 0. };
    let room = (WINDOW_W.get() - LEAST_VIEW) / (docks[0] + docks[1] + render);
    scale.min(room.max(1.))
}

/// `el` at the size of `area`.
pub(crate) fn scaled(area: Area, el: impl IntoElement) -> AnyElement {
    match zoom(area) {
        1. => el.into_any_element(),
        z => zoomed(z, el).into_any_element(),
    }
}

/// The height of the window in the pixels of the panels.
pub(crate) fn window_h(window: &Window) -> Pixels {
    window.viewport_size().height / (zoom(Area::Panels) / window.area_zoom())
}

/// Whether the stage is too narrow for the Items and History cards at both its sides. Read before `begin`.
pub(super) fn narrow(window: &Window) -> bool {
    let safe = crate::ui::compact::now().safe;
    WINDOW_W.set(window.viewport_size().width.as_f32() - safe.left - safe.right);
    let cards = |side| now().at_side(side, |p| matches!(p, Part::Items | Part::History));
    let sides = [Place::Left, Place::Right].map(|s| cards(s).into_iter().map(taken).fold(0., f32::max) + FLOAT_GAP);
    let stage = WINDOW_W.get() - super::render_dock::reserved();
    let free = stage - sides[0] - sides[1] - bare_rail() - CONTROLS_ROOM;
    NARROW.set(!crate::ui::compact::on() && free < LEAST_VIEW);
    NARROW.get()
}

/// Before the panels of a frame draw.
pub(super) fn begin(shown: Shown, cx: &App) {
    SHOWN.set(shown);
    COVERED.set((crate::plugins::sheet::host::is_open(cx), crate::home::is_shown(cx)));
}

fn shown(part: Part) -> bool {
    SHOWN.get().has(part)
}

/// Where `part` stands now, None while it finds its own place over the view.
pub(crate) fn place(part: Part) -> Option<Place> {
    match crate::ui::compact::on() {
        true => None,
        false => now().place(part),
    }
}

/// Whether a panel that finds its own place by default stands in a column or floats where somebody put it.
pub(crate) fn hosted(part: Part) -> bool {
    place(part).is_some() && !(part == Part::Plugins && COVERED.get().0)
}

pub(crate) fn rail() -> RailAt {
    match crate::ui::compact::on() {
        true => RailAt::Left,
        false => now().rail,
    }
}

/// What the tool rail takes off the top of the stage while it lies there.
pub(crate) fn bar() -> f32 {
    match rail() == RailAt::Top && !COVERED.get().1 {
        true => RAIL_BAR * zoom(Area::Rail),
        false => 0.,
    }
}

pub(crate) fn now() -> Layout {
    if let Some(l) = LIVE.get() {
        return l;
    }
    let version = settings::version();
    SAVED.with_borrow_mut(|saved| match saved {
        Some((of, l)) if *of == version => *l,
        _ => {
            let l = settings::read::<Value>(KEY).map(|v| Layout::read(&v)).unwrap_or_default();
            *saved = Some((version, l));
            l
        }
    })
}

fn save(l: Layout) {
    LIVE.set(None);
    if l == Layout::default() {
        settings::remove(&[KEY]);
    } else {
        settings::write(KEY, &l.write());
    }
}

/// `items.width=400,history.width=230` as the settings file would hold it.
#[cfg(feature = "shot")]
pub(crate) fn shot(spec: &str) {
    let mut out = json!({});
    for (field, value) in spec.split(',').filter_map(|f| f.trim().split_once('=')) {
        let (part, field) = field.split_once('.').unwrap_or(("", field));
        let value = value.parse::<f64>().map_or_else(|_| json!(value), |n| json!(n));
        match part {
            "" => out[field] = value,
            _ => out[part][field] = value,
        }
    }
    save(Layout::read(&out));
}

fn change(edit: impl FnOnce(&mut Layout)) {
    let mut l = now();
    edit(&mut l);
    save(l);
}

/// The widest a docked panel may be in this window, what its default width takes at 100 percent even when that crowds
/// the view.
fn room(part: Part) -> f32 {
    let stage = match part {
        Part::Render => WINDOW_W.get(),
        _ => WINDOW_W.get() - super::render_dock::reserved(),
    };
    ((stage - MIDDLE) / 2.).max(part.docked_width()) / zoom(Area::Panels)
}

/// The shown panels in the column `part` stands in, itself always.
fn column_of(part: Part) -> Vec<Part> {
    match place(part) {
        Some(side) if side != Place::Float && part != Part::Render => now().at_side(side, |p| p == part || shown(p)),
        _ => vec![part],
    }
}

/// The widest the edge of `part` lets it be in this window.
pub(super) fn most(part: Part) -> f32 {
    let most = |p: Part| p.spec().most.min(room(p).max(p.spec().least));
    match place(part) {
        Some(Place::Float) => part.spec().most.min(afloat()),
        _ => column_of(part).into_iter().map(most).fold(0., f32::max),
    }
}

/// A docked card with its edge beside it, as a card clips what leaves it.
pub(crate) fn wrap(card: Div, edge: AnyElement) -> Div {
    div().relative().max_h_full().flex().flex_col().child(card.min_h_0()).child(edge)
}

/// The widest a floating panel may be in this window.
fn afloat() -> f32 {
    ((host::stage().0 - 2. * FLOAT_GAP) / zoom(Area::Panels)).max(LEAST_H)
}

/// How wide a docked panel would be on its own. It gives way in a narrower window and has its width back in a wider one.
fn alone(part: Part) -> f32 {
    now().spots[part as usize].width.unwrap_or(part.docked_width()).min(room(part).max(part.spec().least))
}

/// What a docked panel takes off the stage on its own.
fn taken(part: Part) -> f32 {
    alone(part) * zoom(Area::Panels)
}

/// The rail at the right shows its names in tooltips.
fn bare_rail() -> f32 {
    RAIL_TILE * zoom(Area::Rail) + FLOAT_GAP
}

/// How wide `part` is now, in a column as wide as the widest panel there.
pub(crate) fn width(part: Part) -> f32 {
    let wanted = || now().spots[part as usize].width.unwrap_or(part.default_width());
    match place(part) {
        None if part.home().is_some() => alone(part),
        None => wanted(),
        Some(Place::Float) => wanted().min(afloat()),
        Some(_) => column_of(part).into_iter().map(alone).fold(0., f32::max),
    }
}

/// What the panels at `side` take with the gap after them. Items and History count while they are hidden too, so
/// nothing in the view moves as they come and go, but not in a narrow stage, where they are closed most of the time.
fn side(side: Place) -> f32 {
    let counts = |p: Part| shown(p) || !NARROW.get() && matches!(p, Part::Items | Part::History);
    let widest = now().at_side(side, counts).into_iter().map(taken).fold(0., f32::max);
    if widest > 0. {
        widest + FLOAT_GAP
    } else {
        0.
    }
}

/// What the panels at the left and the rail with its labels take off the left of the stage.
pub(crate) fn left_clear() -> f32 {
    FLOAT_GAP + side(Place::Left) + if rail() == RailAt::Left { RAIL_ROOM * zoom(Area::Rail) } else { 0. }
}

/// What the panels at the right and the view controls take off the right of the stage.
pub(crate) fn right_clear() -> f32 {
    FLOAT_GAP + side(Place::Right) + CONTROLS_ROOM + if rail() == RailAt::Right { bare_rail() } else { 0. }
}

/// What the rail takes at the right edge itself, nothing while a column of panels stands between them.
pub(crate) fn edge_rail() -> f32 {
    if rail() == RailAt::Right && side(Place::Right) == 0. {
        bare_rail()
    } else {
        0.
    }
}

/// The right inset, the width and the most width of a panel left of the right column in a stage `stage_w` wide, over
/// that column when the stage is too narrow for both, all in the pixels of the panels.
pub(crate) fn beside(part: Part, stage_w: f32) -> (f32, f32, f32) {
    let (wanted, clear) = (width(part), right_clear() / zoom(Area::Panels));
    let free = stage_w - clear - FLOAT_GAP;
    if free >= wanted.min(part.default_width()) {
        return (clear, wanted.min(free), free);
    }
    let most = (stage_w - 2. * FLOAT_GAP).max(200.);
    (FLOAT_GAP, wanted.min(most), most)
}
