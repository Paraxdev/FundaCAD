//! Where the views stand on the page and at which scale.

use crate::flat::{Flat, P};
use crate::model::{Drawing, Projection, Side};
use crate::paper::{self, Rect};

/// Room left beside each view for its dimensions.
const GAP: f64 = 22.0;
const MOST_GAP: f64 = 45.0;
/// A dimension line stands 10 off its view and its witness lines run past it.
const OFF_TITLE: f64 = 16.0;
/// The part of the drawing's scale the pictorial view keeps at least.
const LEAST_ISO: f64 = 0.4;

/// The engine's answer: each side it was asked for and what it looks like.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub sides: Vec<Side>,
    pub flats: Vec<Flat>,
}

impl Seen {
    pub fn index(&self, side: Side) -> Option<usize> {
        self.sides.iter().position(|s| *s == side).filter(|i| *i < self.flats.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub side: Side,
    /// Which of the engine's views it draws.
    pub view: usize,
    /// The page point the middle of its bounds stands on.
    pub at: P,
    pub scale: [u32; 2],
    pub rect: Rect,
}

impl Placed {
    pub fn ratio(&self) -> f64 {
        paper::ratio(self.scale)
    }

    pub fn to_page(&self, flat: &Flat, p: P) -> P {
        let (m, s) = (flat.middle(), self.ratio());
        [self.at[0] + (p[0] - m[0]) * s, self.at[1] - (p[1] - m[1]) * s]
    }

    pub fn to_model(&self, flat: &Flat, p: P) -> P {
        let (m, s) = (flat.middle(), self.ratio());
        [m[0] + (p[0] - self.at[0]) / s, m[1] - (p[1] - self.at[1]) / s]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub views: Vec<Placed>,
    pub scale: [u32; 2],
    /// False when the scale the person chose leaves the frame too small.
    pub fits: bool,
}

/// The column and row a view stands in around the front view.
fn cell(p: Projection, s: Side) -> (i32, i32) {
    let way = if p == Projection::First { 1 } else { -1 };
    match s {
        Side::Front | Side::Iso => (0, 0),
        Side::Top => (0, way),
        Side::Bottom => (0, -way),
        Side::Left => (way, 0),
        Side::Right => (-way, 0),
        Side::Back => (2, 0),
    }
}

struct Item {
    side: Side,
    view: usize,
    cell: (i32, i32),
    size: P,
    scale: [u32; 2],
}

/// The middle of each line along one axis, None when they need more room than there is.
fn lines(items: &[Item], axis: usize, from: f64, to: f64, force: bool) -> Option<Vec<(i32, f64)>> {
    let of = |i: &Item| if axis == 0 { i.cell.0 } else { i.cell.1 };
    let mut keys: Vec<i32> = items.iter().map(of).collect();
    keys.sort_unstable();
    keys.dedup();
    let sizes: Vec<f64> =
        keys.iter().map(|k| items.iter().filter(|i| of(i) == *k).map(|i| i.size[axis]).fold(0.0, f64::max)).collect();
    let free = to - from - sizes.iter().sum::<f64>();
    let gaps = keys.len() as f64 + 1.0;
    if free < gaps * GAP && !force {
        return None;
    }
    let gap = (free / gaps).clamp(GAP, MOST_GAP);
    let whole = sizes.iter().sum::<f64>() + gap * (keys.len() as f64 - 1.0);
    let mut at = (from + to - whole) / 2.0;
    let mut out = Vec::new();
    for (k, s) in keys.iter().zip(sizes) {
        out.push((*k, at + s / 2.0));
        at += s + gap;
    }
    Some(out)
}

fn arrange(items: &[Item], room: Rect, title: Rect, force: bool) -> Option<Vec<Placed>> {
    let [l, t, r, b] = room.0;
    let (xs, ys) = (lines(items, 0, l, r, force)?, lines(items, 1, t, b, force)?);
    let on = |v: &[(i32, f64)], k: i32| v.iter().find(|l| l.0 == k).map_or(0.0, |l| l.1);
    let placed: Vec<Placed> = items
        .iter()
        .map(|i| {
            let at = [on(&xs, i.cell.0), on(&ys, i.cell.1)];
            let rect = Rect::about(at, i.size[0], i.size[1]);
            Placed { side: i.side, view: i.view, at, scale: i.scale, rect }
        })
        .collect();
    (force || placed.iter().all(|p| !p.rect.grown(OFF_TITLE).meets(&title))).then_some(placed)
}

/// The corners the pictorial view may take, those that add no row or column first.
fn corners(p: Projection, items: &[Item]) -> Vec<(i32, i32)> {
    let mut all = if p == Projection::First {
        vec![(1, 1), (1, -1), (-1, 1), (-1, -1)]
    } else {
        vec![(1, -1), (1, 1), (-1, -1), (-1, 1)]
    };
    let new = |c: &(i32, i32)| {
        usize::from(!items.iter().any(|i| i.cell.0 == c.0)) + usize::from(!items.iter().any(|i| i.cell.1 == c.1))
    };
    all.sort_by_key(new);
    all
}

pub fn layout(d: &Drawing, seen: &Seen) -> Layout {
    let (frame, title) = (paper::frame(d), paper::title_block(d));
    let [l, t, r, _] = frame.0;
    let rooms = [frame, Rect([l, t, r, title.0[1]])];
    let size = |i: usize, s: [u32; 2]| seen.flats[i].size().map(|v| v * paper::ratio(s));

    let flat_views: Vec<(usize, Side)> =
        d.views.iter().filter(|v| v.side != Side::Iso).filter_map(|v| Some((seen.index(v.side)?, v.side))).collect();
    let iso = d.has(Side::Iso).then(|| seen.index(Side::Iso)).flatten();
    let try_at = |scale: [u32; 2], force: bool| -> Option<Vec<Placed>> {
        let ortho = || -> Vec<Item> {
            let item = |&(view, side): &(usize, Side)| Item {
                side,
                view,
                cell: cell(d.projection, side),
                size: size(view, scale),
                scale,
            };
            flat_views.iter().map(item).collect()
        };
        let Some(iso) = iso else { return rooms.iter().find_map(|r| arrange(&ortho(), *r, title, force)) };
        let pictorial = |cell, s| Item { side: Side::Iso, view: iso, cell, size: size(iso, s), scale: s };
        if flat_views.is_empty() {
            return rooms.iter().find_map(|r| arrange(&[pictorial((0, 0), scale)], *r, title, force));
        }
        let least = paper::ratio(scale) * LEAST_ISO;
        let smaller = paper::scales(d.standard).iter().copied().filter(|s| paper::ratio(*s) < paper::ratio(scale));
        for s in std::iter::once(scale).chain(smaller.filter(|s| paper::ratio(*s) >= least)) {
            for c in corners(d.projection, &ortho()) {
                let mut items = ortho();
                items.push(pictorial(c, s));
                if let Some(v) = rooms.iter().find_map(|r| arrange(&items, *r, title, false)) {
                    return Some(v);
                }
            }
        }
        force.then(|| {
            let mut items = ortho();
            items.push(pictorial(corners(d.projection, &items)[0], scale));
            arrange(&items, rooms[0], title, true).unwrap_or_default()
        })
    };

    let all = paper::scales(d.standard);
    let (scale, found) = match d.scale {
        Some(s) => (s, try_at(s, false)),
        None => all.iter().find_map(|s| Some((*s, Some(try_at(*s, false)?)))).unwrap_or((all[all.len() - 1], None)),
    };
    let fits = found.is_some();
    let mut views = found.or_else(|| try_at(scale, true)).unwrap_or_default();
    let shift = |s: Side| d.views.iter().find(|v| v.side == s).map(|v| v.shift).unwrap_or_default();
    let front = shift(Side::Front);
    for v in &mut views {
        let own = shift(v.side);
        let by = match v.side {
            Side::Front => front,
            Side::Iso => own,
            Side::Top | Side::Bottom => [front[0], front[1] + own[1]],
            Side::Left | Side::Right | Side::Back => [front[0] + own[0], front[1]],
        };
        v.at = [v.at[0] + by[0], v.at[1] + by[1]];
        let [w, h] = [v.rect.w(), v.rect.h()];
        v.rect = Rect::about(v.at, w, h);
    }
    Layout { views, scale, fits }
}
