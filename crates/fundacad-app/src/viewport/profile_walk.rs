//! extrudeTool.ts onPickKey: Tab and Shift+Tab light the profiles largest first without picking, Space adds the lit
//! one, Enter takes it when nothing is picked yet and begins the drag once something is.

#[cfg(test)]
#[path = "profile_walk_tests.rs"]
mod tests;

use gpui::Context;

use super::Viewport;
use crate::i18n::{self, Arg};
use crate::selection::Pick;

const SAME_AREA: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Pass,
    Light(usize),
    Toggle(usize),
    Take(usize),
    Drag,
    NoneLit,
}

/// Indices of `areas` (area, stored point) largest first, a tie by the point's x, then y, then input order.
pub(super) fn walk_order(areas: &[(f64, [f64; 3])]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..areas.len()).collect();
    order.sort_by(|&a, &b| {
        let ((sa, pa), (sb, pb)) = (areas[a], areas[b]);
        if (sb - sa).abs() > SAME_AREA {
            return sb.total_cmp(&sa);
        }
        pa[0].total_cmp(&pb[0]).then(pa[1].total_cmp(&pb[1])).then(a.cmp(&b))
    });
    order
}

/// The next place in a ring of `count`, nothing lit steps onto the first going forward and the last going back.
pub(super) fn walk_step(count: usize, at: Option<usize>, back: bool) -> Option<usize> {
    match (count, at) {
        (0, _) => None,
        (_, Some(i)) if i < count => Some(if back { (i + count - 1) % count } else { (i + 1) % count }),
        _ => Some(if back { count - 1 } else { 0 }),
    }
}

/// `lit` is the lit profile's place in the walk, `stale` that one was lit but a rebuild took it away.
pub(super) fn walk_act(key: &str, shift: bool, count: usize, lit: Option<usize>, stale: bool, held: bool) -> Act {
    match key {
        "tab" => walk_step(count, lit, shift).map_or(Act::Pass, Act::Light),
        _ if shift => Act::Pass,
        "space" => match lit {
            Some(i) => Act::Toggle(i),
            None if stale => Act::NoneLit,
            None => Act::Pass,
        },
        "enter" if held => Act::Drag,
        "enter" => lit.map_or(Act::NoneLit, Act::Take),
        _ => Act::Pass,
    }
}

struct Unit {
    sketch: String,
    point: [f64; 3],
    area: f64,
    holes: usize,
}

impl Viewport {
    pub fn walks_profiles(&self) -> bool {
        self.arm().is_some() && self.arm() == self.extrude_regions()
    }

    /// Whether Space would add the lit profile. The value box has the keyboard once one is picked, a Space there is
    /// typed otherwise.
    pub fn walk_adds(&self) -> bool {
        let Some((feature, sketch, point)) = &self.profiles.lit else { return false };
        self.walks_profiles()
            && self.tool.as_ref().is_some_and(|t| t.feature == *feature)
            && !self.held_areas().iter().any(|a| a.holds(sketch, *point))
    }

    /// The running extrude's keys while it picks its profiles, false when the key is not the walk's.
    pub fn profile_walk_key(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        if !self.walks_profiles() {
            return false;
        }
        let Some(feature) = self.tool.as_ref().map(|t| t.feature.clone()) else { return false };
        let units = self.walk_units();
        let lit = self.profiles.lit.take().filter(|(f, ..)| *f == feature);
        let at = lit.as_ref().and_then(|(_, k, p)| units.iter().position(|u| u.sketch == *k && u.point == *p));
        let act = walk_act(key, shift, units.len(), at, lit.is_some() && at.is_none(), self.holds_targets());
        self.profiles.lit = at.and(lit);
        let pick = |u: &Unit| Pick::Area { sketch: u.sketch.clone(), point: u.point };
        match act {
            Act::Pass => return false,
            Act::Light(i) => {
                let u = &units[i];
                self.profiles.lit = Some((feature, u.sketch.clone(), u.point));
                self.profiles.hover = Some((u.sketch.clone(), u.point));
                let words = self.walk_words(&units, i);
                self.hint(words, cx);
            }
            Act::Toggle(i) => {
                self.pick_target(pick(&units[i]), false, cx);
                let picked = (0..units.len()).filter(|&n| self.unit_held(&units[n])).count();
                let walk = self.walk_words(&units, i);
                let args = [("walk", Arg::from(walk)), ("picked", picked.into()), ("total", units.len().into())];
                self.hint(i18n::t_with("tool.extrude.pickedOf", &args), cx);
            }
            Act::Take(i) => {
                self.profiles.lit = None;
                self.pick_target(pick(&units[i]), false, cx);
                if self.holds_targets() {
                    self.set_arm(None, cx);
                }
            }
            Act::Drag => {
                self.profiles.lit = None;
                self.set_arm(None, cx);
            }
            Act::NoneLit => self.say(i18n::t("tool.extrude.noneLit"), cx),
        }
        cx.notify();
        true
    }

    fn walk_units(&mut self) -> Vec<Unit> {
        self.refresh_profiles();
        let all: Vec<Unit> = self
            .profiles
            .shown
            .iter()
            .flat_map(|s| &s.areas)
            .map(|a| Unit {
                sketch: a.sketch.clone(),
                point: a.point,
                area: super::profiles::area_of(a),
                holes: a.holes.len(),
            })
            .collect();
        let order = walk_order(&all.iter().map(|u| (u.area, u.point)).collect::<Vec<_>>());
        let mut slots: Vec<Option<Unit>> = all.into_iter().map(Some).collect();
        order.into_iter().filter_map(|i| slots[i].take()).collect()
    }

    fn unit_held(&self, u: &Unit) -> bool {
        self.held_areas().iter().any(|a| a.holds(&u.sketch, u.point))
    }

    fn walk_words(&self, units: &[Unit], i: usize) -> String {
        let u = &units[i];
        let args = [
            ("index", Arg::from(i + 1)),
            ("count", units.len().into()),
            ("area", crate::prefs::units::current().spell_area(u.area).into()),
            ("holes", u.holes.into()),
            ("shapes", 1usize.into()),
            ("picked", self.unit_held(u).into()),
        ];
        i18n::t_with("tool.extrude.walk", &args)
    }
}
