//! What the rail shows and how a family answers a press, FundaCAD 1's ui/railDefs.ts, ui/holdGesture.ts,
//! ui/selectionTools.ts and the mode switch of ToolRail.vue, kept apart from drawing so it can be tested.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::SharedString;

use super::sketch::Slot;
use crate::plugins::offers::Offer;
use crate::ribbon::{self, Item, ToolItem};
use crate::selection::{PickKind, Selection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Model,
    Selection,
    Sketch,
    /// A modelling tool holds the screen and the rail steps back to it.
    Running,
}

pub fn mode(sketching: bool, running: bool, selected: bool) -> Mode {
    match (sketching, running, selected) {
        (true, _, _) => Mode::Sketch,
        (_, true, _) => Mode::Running,
        (_, _, true) => Mode::Selection,
        _ => Mode::Model,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub action: SharedString,
    pub label: SharedString,
    pub glyph: SharedString,
    pub keys: Option<SharedString>,
    /// The short name inside its family, "Center" under Rectangle, None to use the label.
    pub variant: Option<SharedString>,
}

impl Tool {
    pub fn short(&self) -> &SharedString {
        self.variant.as_ref().unwrap_or(&self.label)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// On the rail it runs the variant on its face and remembers the last one picked, a hold, right click or its corner
    /// shows the rest. Inside a category it is a row that opens them as a second column.
    Variants,
    /// Only opens its flyout.
    Category,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub id: SharedString,
    pub label: SharedString,
    pub glyph: SharedString,
    pub style: Style,
    pub items: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Tool(Tool),
    Family(Family),
    /// A small gap that splits the entries into groups, its id only a key.
    Gap(SharedString),
}

impl Entry {
    pub fn key(&self) -> &SharedString {
        match self {
            Entry::Tool(t) => &t.action,
            Entry::Family(f) => &f.id,
            Entry::Gap(id) => id,
        }
    }
}

pub type Hint<'a> = &'a dyn Fn(&str) -> Option<SharedString>;

pub fn tool(t: &ToolItem, hint: Hint) -> Tool {
    Tool {
        action: t.action.into(),
        label: crate::i18n::t(t.label).into(),
        glyph: t.glyph.into(),
        keys: hint(t.action),
        variant: None,
    }
}

fn variants(id: &str, label: &str, glyph: &str, children: &[ToolItem], hint: Hint) -> Family {
    Family {
        id: format!("fam:{id}").into(),
        label: crate::i18n::t(label).into(),
        glyph: glyph.into(),
        style: Style::Variants,
        items: children.iter().map(|c| Entry::Tool(tool(c, hint))).collect(),
    }
}

/// FundaCAD.Printing's commands on the Print tile, as `(id, glyph)`.
pub const PRINT_TOOLS: [(&str, &str); 5] = [
    ("open-in-slicer", "export"),
    ("update-in-slicer", "export"),
    ("send-to-printer", "printing/print"),
    ("printer-camera", "camera"),
    ("printers", "settings"),
];

/// The Print tile, holding the printing commands that `built` has, or none while the plugin is off.
pub fn print_family(built: &[(&str, SharedString)], label: SharedString, hint: Hint) -> Option<Family> {
    let items: Vec<Entry> = ribbon::PRINT
        .iter()
        .map(|t| (t.action, t.glyph))
        .chain(PRINT_TOOLS)
        .filter_map(|(id, glyph)| {
            let (_, text) = built.iter().find(|(b, _)| *b == id)?;
            Some(Entry::Tool(Tool {
                action: id.into(),
                label: text.clone(),
                glyph: glyph.into(),
                keys: hint(id),
                variant: None,
            }))
        })
        .collect();
    (!items.is_empty()).then(|| Family {
        id: "Print".into(),
        label,
        glyph: "printing/print".into(),
        style: Style::Category,
        items,
    })
}

/// The rail less the tools `off` names, any family left empty, and any gap left at an end or beside another.
pub fn without(entries: Vec<Entry>, off: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    let kept = entries.into_iter().filter_map(|e| match e {
        Entry::Tool(t) if off(&t.action) => None,
        Entry::Tool(t) => Some(Entry::Tool(t)),
        g @ Entry::Gap(_) => Some(g),
        Entry::Family(f) => {
            let items = without(f.items, off);
            (!items.is_empty()).then_some(Entry::Family(Family { items, ..f }))
        }
    });
    let mut out: Vec<Entry> = Vec::new();
    for e in kept {
        let gap = matches!(e, Entry::Gap(_));
        if gap && out.last().is_none_or(|l| matches!(l, Entry::Gap(_))) {
            continue;
        }
        out.push(e);
    }
    if matches!(out.last(), Some(Entry::Gap(_))) {
        out.pop();
    }
    out
}

/// The model rail with nothing selected: Sketch on its own, then each ribbon group as a category, a nested family as
/// one row that opens its variants beside it.
pub fn model_rail(hint: Hint) -> Vec<Entry> {
    let mut out = vec![Entry::Tool(tool(&ribbon::SKETCH, hint))];
    for g in ribbon::MODEL {
        let items: Vec<Entry> = g
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| match item {
                Item::Tool(t) => Entry::Tool(tool(t, hint)),
                Item::Gap => Entry::Gap(format!("gap:{}:{i}", g.label).into()),
                Item::Family { id, label, glyph, children } => {
                    Entry::Family(variants(id, label, glyph, children, hint))
                }
            })
            .collect();
        out.push(Entry::Family(Family {
            id: g.label.into(),
            label: crate::i18n::t(g.heading).into(),
            glyph: g.glyph.into(),
            style: Style::Category,
            items,
        }));
    }
    out
}

/// The drawing tools inside a sketch: one flat column, each family one variants tile.
pub fn sketch_rail(hint: Hint) -> Vec<Entry> {
    let tool = |t: &super::sketch::Tool| Tool {
        action: t.action.into(),
        label: crate::i18n::t(t.label).into(),
        glyph: t.glyph.into(),
        keys: hint(t.action),
        variant: t.variant.map(|k| crate::i18n::t(k).into()),
    };
    super::sketch::SLOTS
        .iter()
        .enumerate()
        .map(|(i, s)| match s {
            Slot::Gap => Entry::Gap(format!("gap:sketch:{i}").into()),
            Slot::Tool(t) => Entry::Tool(tool(t)),
            Slot::Family { id, label, items } => Entry::Family(Family {
                id: format!("sketch:{id}").into(),
                label: crate::i18n::t(label).into(),
                glyph: items[0].glyph.into(),
                style: Style::Variants,
                items: items.iter().map(|t| Entry::Tool(tool(t))).collect(),
            }),
        })
        .collect()
}

/// The variant a family's face runs: the one last picked, else the first. A variant this build cannot run is passed
/// over for the first that it can, the face falls back to the plain first only when none of them runs.
pub fn face_of<'a>(f: &'a Family, chosen: Option<&str>, runs: impl Fn(&str) -> bool) -> Option<&'a Tool> {
    let tools = || f.items.iter().filter_map(|e| if let Entry::Tool(t) = e { Some(t) } else { None });
    chosen
        .and_then(|c| tools().find(|t| t.action == c && runs(&t.action)))
        .or_else(|| tools().find(|t| runs(&t.action)))
        .or_else(|| tools().next())
}

/// The tool `name` means, by its action or its label with spaces or dashes, and the families it is folded into, the
/// outermost first.
pub fn path_of(sketching: bool, name: &str) -> Option<(SharedString, Vec<(SharedString, SharedString)>)> {
    fn walk(entries: &[Entry], name: &str, over: &mut Vec<(SharedString, SharedString)>) -> Option<SharedString> {
        for e in entries {
            match e {
                Entry::Tool(t) if [&t.action, &t.label].iter().any(|n| plain(n) == name) => {
                    return Some(t.action.clone())
                }
                Entry::Family(f) => {
                    over.push((f.id.clone(), f.label.clone()));
                    if let Some(found) = walk(&f.items, name, over) {
                        return Some(found);
                    }
                    over.pop();
                }
                _ => {}
            }
        }
        None
    }
    let mut over = Vec::new();
    let found = walk(&all(sketching), &plain(name), &mut over)?;
    Some((found, over))
}

fn plain(name: &str) -> String {
    crate::guide::wait::match_name(name).replace(' ', "-")
}

fn all(sketching: bool) -> Vec<Entry> {
    if sketching {
        sketch_rail(&|_| None)
    } else {
        model_rail(&|_| None)
    }
}

/// Every tool of the rail as (action, label).
pub fn tool_names(sketching: bool) -> Vec<(SharedString, SharedString)> {
    fn walk(entries: Vec<Entry>, out: &mut Vec<(SharedString, SharedString)>) {
        for e in entries {
            match e {
                Entry::Tool(t) => out.push((t.action, t.label)),
                Entry::Family(f) => walk(f.items, out),
                Entry::Gap(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(all(sketching), &mut out);
    out
}

/// A family by id, also one kept inside a category.
pub fn find<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Family> {
    entries.iter().find_map(|e| match e {
        Entry::Family(f) if f.id == id => Some(f),
        Entry::Family(f) => find(&f.items, id),
        _ => None,
    })
}

/// The family a tool belongs to, so arming it from a key puts it on the face.
pub fn family_of<'a>(entries: &'a [Entry], action: &str) -> Option<&'a Family> {
    entries.iter().find_map(|e| match e {
        Entry::Family(f) if f.style == Style::Variants && f.items.iter().any(|i| i.key() == action) => Some(f),
        Entry::Family(f) => family_of(&f.items, action),
        _ => None,
    })
}

/// A tool armed from its key becomes its family's face, as FundaCAD 1's rail did, so L or A turn Curve to Line or Arc.
pub fn follow_armed(entries: &[Entry], chosen: &mut HashMap<SharedString, SharedString>, armed: &str) {
    if let Some(f) = family_of(entries, armed) {
        chosen.insert(f.id.clone(), armed.to_owned().into());
    }
}

/// A flyout row's height, the kit's dense menu row.
pub fn flyout_row() -> f32 {
    crate::ui::compact::press(crate::ui::tokens::MENU_DENSE_ROW)
}
/// What a card adds around its rows, its padding and the gap to the next card.
pub const FLYOUT_CARD: f32 = 2. * crate::ui::tokens::FLOAT_LIST_PAD + 2. + 6.;

/// Rows one flyout column holds in a window this tall, at least one.
pub fn flyout_rows(window_h: f32) -> usize {
    let fit = ((window_h - 2. * FLYOUT_CARD) / flyout_row()).floor().max(0.) as usize;
    fit.max(1)
}

/// The entries split at their gaps into cards, empty ones dropped.
pub fn cards(entries: &[Entry]) -> Vec<&[Entry]> {
    entries.split(|e| matches!(e, Entry::Gap(_))).filter(|c| !c.is_empty()).collect()
}

/// Cards of these row counts packed into as few columns as fit `rows` each: one column whenever the window allows, a
/// card moves whole to the next column, and a card taller than a column is cut. Each column lists (card, from, to).
pub fn pack(cards: &[usize], rows: usize) -> Vec<Vec<(usize, usize, usize)>> {
    let rows = rows.max(1);
    let over = FLYOUT_CARD / flyout_row();
    let cap = rows as f32 + over;
    let mut cols: Vec<Vec<(usize, usize, usize)>> = vec![Vec::new()];
    let mut used = 0f32;
    for (i, &n) in cards.iter().enumerate() {
        let mut from = 0;
        while from < n {
            let room = (cap - used - over).floor().max(0.) as usize;
            let left = n - from;
            if used > 0. && (room == 0 || (left as f32 + over > cap - used && left <= rows)) {
                cols.push(Vec::new());
                used = 0.;
                continue;
            }
            let take = left.min(room.max(1));
            cols.last_mut().expect("pushed above").push((i, from, from + take));
            used += take as f32 + over;
            from += take;
        }
    }
    cols.retain(|c| !c.is_empty());
    cols
}

/// How many gaps the entries carry, the rail fit counts their height.
pub fn gaps(entries: &[Entry]) -> usize {
    entries.iter().filter(|e| matches!(e, Entry::Gap(_))).count()
}

/// The entries that take a rail row, so not the gaps.
pub fn rows(entries: &[Entry]) -> usize {
    entries.len() - gaps(entries)
}

/// A click (about 80 to 150 ms) never trips it, the touch convention of about 500 ms is too slow for a toolbar.
pub const HOLD: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    Idle,
    Pressing {
        group: SharedString,
        variants: bool,
    },
    /// Reached by holding, or straight away from a right click.
    Open {
        group: SharedString,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum HoldEvent {
    Press {
        group: SharedString,
        variants: bool,
    },
    Hold,
    /// `over` is the flyout row under the pointer, as (group, action).
    Release {
        over: Option<(SharedString, SharedString)>,
    },
    ContextMenu {
        group: SharedString,
        variants: bool,
    },
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    None,
    Open(SharedString),
    Close,
    /// Leaves the default alone: a click is a use of it, not a vote for it.
    RunDefault(SharedString),
    /// Runs this variant and makes it the family's new face.
    Pick {
        group: SharedString,
        action: SharedString,
    },
}

impl Hold {
    pub fn group(&self) -> Option<&SharedString> {
        match self {
            Hold::Idle => None,
            Hold::Pressing { group, .. } | Hold::Open { group } => Some(group),
        }
    }
}

/// Total: every event is legal in every phase, a release can come with no press after a drag out of the window and a
/// timer can fire into a phase that moved on.
pub fn hold_step(state: &Hold, ev: HoldEvent) -> (Hold, Effect) {
    match ev {
        HoldEvent::Press { group, variants } => match state {
            // A press on a face closes the flyout and still runs, also on the face that owns the flyout.
            Hold::Open { .. } => (Hold::Pressing { group, variants }, Effect::Close),
            _ => (Hold::Pressing { group, variants }, Effect::None),
        },
        HoldEvent::Hold => match state {
            Hold::Pressing { group, variants: true } => {
                (Hold::Open { group: group.clone() }, Effect::Open(group.clone()))
            }
            _ => (state.clone(), Effect::None),
        },
        HoldEvent::Release { over } => match state {
            Hold::Pressing { group, .. } => (Hold::Idle, Effect::RunDefault(group.clone())),
            Hold::Open { group } => match over {
                Some((g, action)) if g == *group => (Hold::Idle, Effect::Pick { group: g, action }),
                _ => (Hold::Idle, Effect::Close),
            },
            Hold::Idle => (Hold::Idle, Effect::None),
        },
        HoldEvent::ContextMenu { group, variants } => match variants {
            false => (Hold::Idle, if matches!(state, Hold::Open { .. }) { Effect::Close } else { Effect::None }),
            true => (Hold::Open { group: group.clone() }, Effect::Open(group)),
        },
        HoldEvent::Cancel => {
            (Hold::Idle, if matches!(state, Hold::Open { .. }) { Effect::Close } else { Effect::None })
        }
    }
}

/// How long a flyout a hover put up waits once the pointer is off its tile and the flyout, so a diagonal run from the
/// caret to the flyout's far tiles keeps it up.
pub const HOVER_GRACE: Duration = Duration::from_millis(250);

/// A hover opened flyout's leave clock: `left` is when the pointer went off the tile and the flyout, it is None while
/// the pointer is on them. Returns the new clock and whether the flyout closes now. A pressed flyout never closes here.
pub fn hover_step(by_hover: bool, inside: bool, left: Option<Instant>, now: Instant) -> (Option<Instant>, bool) {
    match (by_hover, inside, left) {
        (false, ..) | (true, true, _) => (None, false),
        (true, false, None) => (Some(now), false),
        (true, false, Some(at)) => (Some(at), now.duration_since(at) >= HOVER_GRACE),
    }
}

/// What Esc does with a flyout up, as (close it, keep Esc from everything else). A flyout a hover put up closes and
/// lets Esc on to the tool, and a focused field keeps its own Esc either way.
pub fn escape(open: bool, by_hover: bool, typing: bool) -> (bool, bool) {
    (open, open && !by_hover && !typing)
}

/// What a selection is made of, by the kinds the tools consume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub edge: usize,
    pub area: usize,
    pub face: usize,
    pub body: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Edge,
    Area,
    Face,
    Body,
}

/// Bodies come last, not never, so a two body selection still offers the booleans.
const RANK: [Kind; 4] = [Kind::Edge, Kind::Area, Kind::Face, Kind::Body];

impl Kind {
    pub fn pick(self) -> PickKind {
        match self {
            Kind::Edge => PickKind::Edge,
            Kind::Area => PickKind::Area,
            Kind::Face => PickKind::Face,
            Kind::Body => PickKind::Body,
        }
    }
}

impl Counts {
    pub fn of(sel: &Selection) -> Self {
        let n = |k| sel.of(k).len();
        Counts { edge: n(PickKind::Edge), area: n(PickKind::Area), face: n(PickKind::Face), body: n(PickKind::Body) }
    }

    pub fn get(self, k: Kind) -> usize {
        match k {
            Kind::Edge => self.edge,
            Kind::Area => self.area,
            Kind::Face => self.face,
            Kind::Body => self.body,
        }
    }

    pub fn primary(self) -> Option<(Kind, usize)> {
        RANK.into_iter().map(|k| (k, self.get(k))).find(|(_, n)| *n > 0)
    }
}

/// FundaCAD 1's TOOL_CAPABILITIES rows whose source is the selection, in their preference order: the kinds a tool
/// consumes and the count it needs. Those of plugins come from `plugins::offers`. Delete Face is left off, it stays on
/// Del and the context menu.
const CAPS: &[(&str, &[Kind], usize)] = &[
    ("fillet", &[Kind::Edge, Kind::Face], 1),
    ("chamfer", &[Kind::Edge, Kind::Face], 1),
    ("presspull", &[Kind::Face], 1),
    ("extrude", &[Kind::Area, Kind::Face], 1),
    ("revolve", &[Kind::Area], 1),
    ("sweep", &[Kind::Area], 1),
    ("pipe", &[Kind::Edge], 1),
    ("loft", &[Kind::Area], 2),
    ("move", &[Kind::Body, Kind::Area], 1),
    ("pattern-linear", &[Kind::Body, Kind::Face], 1),
    ("pattern-circular", &[Kind::Body, Kind::Face], 1),
    ("pattern-path", &[Kind::Body, Kind::Face], 1),
    ("mirror", &[Kind::Body], 1),
    ("boolean-union", &[Kind::Body], 2),
    ("boolean-subtract", &[Kind::Body], 2),
    ("boolean-intersect", &[Kind::Body], 2),
    ("shell", &[Kind::Face], 1),
    ("draft", &[Kind::Face], 1),
    ("fill-surface", &[Kind::Edge], 1),
    ("offset-face", &[Kind::Face], 1),
    ("hole", &[Kind::Face], 1),
];

/// The tools the selection's winning kind feeds and has enough of. A body selection also offers Fillet and Chamfer,
/// which then ask for an edge.
pub fn offers(c: Counts) -> Vec<&'static str> {
    let Some((kind, _)) = c.primary() else { return Vec::new() };
    let live = CAPS
        .iter()
        .filter(|(_, consumes, min)| consumes.contains(&kind) && consumes.iter().any(|k| c.get(*k) >= *min))
        .map(|(id, ..)| *id);
    let body = if kind == Kind::Body { vec!["fillet", "chamfer"] } else { Vec::new() };
    body.into_iter().chain(live).collect()
}

/// Plugin tools with a tile of their own in the selection rail, more of them share one.
const PLUGIN_TILES: usize = 10;

/// The plugin tools `offers` as tiles, or as one tile with a flyout.
pub fn plugin_tiles(offers: Vec<Offer>, hint: Hint) -> Vec<Entry> {
    let fold = offers.len() > PLUGIN_TILES;
    let items: Vec<Entry> = offers
        .into_iter()
        .map(|o| {
            Entry::Tool(Tool { action: o.id.into(), label: o.label, glyph: o.glyph, keys: hint(o.id), variant: None })
        })
        .collect();
    if !fold {
        return items;
    }
    vec![Entry::Family(Family {
        id: "fam:plugins".into(),
        label: crate::i18n::t("plugins.command").into(),
        glyph: crate::plugins::icons::GENERIC.into(),
        style: Style::Category,
        items,
    })]
}

/// "3 faces", the Deselect All button's sub label.
pub fn summary(c: Counts) -> Option<String> {
    let (kind, n) = c.primary()?;
    let key = match kind {
        Kind::Edge => "rail.count.edge",
        Kind::Area => "rail.count.profile",
        Kind::Face => "rail.count.face",
        Kind::Body => "rail.count.body",
    };
    Some(crate::i18n::tr!(key, n = n))
}

/// A ribbon tool by command id, for an offer's name and icon.
pub fn ribbon_tool(action: &str) -> Option<ToolItem> {
    std::iter::once(ribbon::SKETCH)
        .chain(ribbon::MODEL.iter().flat_map(|g| ribbon::leaves(g)))
        .chain(ribbon::PRINT.iter().copied())
        .find(|t| t.action == action)
}
