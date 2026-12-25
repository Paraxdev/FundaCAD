//! The maths of an involute gear pair: every option checked, the radii, angles and center distance worked out.
//! No kernel and no host calls, so the window's side can mount this file too.

use std::f64::consts::PI;

pub const MIN_TEETH: u32 = 5;
pub const MAX_TEETH: u32 = 200;
/// Joining the two halves of a herringbone takes the kernel longer with every tooth and with every tooth a half
/// winds past, over a minute well before the other limits.
pub const MAX_HERRINGBONE_TEETH: u32 = 60;
const MAX_HERRINGBONE_WIND: f64 = 1.5;
const RING_LEAD: u32 = 12;
pub const MIN_WALL: f64 = 0.8;
const NARROWEST_TIP: f64 = 0.1;
/// A twisted gear gets a section at least this often.
pub const STEP_DEGREES: f64 = 10.0;
/// The kernel's time for a twisted gear grows with teeth * sections * (this + sections).
const LOFT_FIXED: f64 = 250.0;
/// Keeps a gear and its mate to about 20 s of the 60 s a feature has.
const MOST_LOFT: f64 = 2.2e6;
/// Points along one flank.
const FLANK: u32 = 7;

pub type P2 = (f64, f64);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tooth {
    Straight,
    Helical,
    Herringbone,
}

/// The numbers as the person gave them, teeth still fractional.
#[derive(Clone, Debug)]
pub struct Options {
    pub ring: bool,
    pub module: f64,
    pub teeth: f64,
    pub width: f64,
    pub pressure_angle: f64,
    pub tooth: Tooth,
    pub helix_angle: f64,
    pub left_hand: bool,
    pub backlash: f64,
    pub auto_shift: bool,
    pub shift: f64,
    pub rim: f64,
    /// The mate's tooth count and the direction it stands in, degrees.
    pub mate: Option<(f64, f64)>,
}

/// A feature's fields as either side of the plugin holds them, a missing one read as `default` or the first
/// of `choices`.
pub trait Read {
    fn num(&self, key: &str, default: f64) -> Result<f64, String>;
    fn flag(&self, key: &str, default: bool) -> Result<bool, String>;
    fn choice(&self, key: &str, choices: &[&'static str]) -> Result<&'static str, String>;
}

impl Options {
    pub fn read(f: &impl Read) -> Result<Options, String> {
        let tooth = match f.choice("tooth", &["straight", "helical", "herringbone"])? {
            "helical" => Tooth::Helical,
            "herringbone" => Tooth::Herringbone,
            _ => Tooth::Straight,
        };
        Ok(Options {
            ring: f.choice("gear", &["outer", "ring"])? == "ring",
            module: f.num("module", 2.0)?,
            teeth: f.num("teeth", 20.0)?,
            width: f.num("width", 10.0)?,
            pressure_angle: f.num("pressureAngle", 20.0)?,
            tooth,
            helix_angle: f.num("helixAngle", 20.0)?,
            left_hand: f.choice("hand", &["right", "left"])? == "left",
            backlash: f.num("backlash", 0.2)?,
            auto_shift: f.flag("autoShift", true)?,
            shift: f.num("shift", 0.0)?,
            rim: f.num("rim", 4.0)?,
            mate: if f.flag("mate", false)? {
                Some((f.num("mateTeeth", 30.0)?, f.num("mateAngle", 0.0)?))
            } else {
                None
            },
        })
    }
}

/// Lengths and angles all the gears of one pair share, across the axis.
#[derive(Clone, Copy)]
struct Basis {
    module: f64,
    /// Module and pressure angle in the plane square to the axis.
    mt: f64,
    at: f64,
    cos_helix: f64,
    backlash: f64,
}

/// One gear's outline. For a ring it is the outline cut out of the disc, `tip` then being the ring's root.
#[derive(Clone, Debug)]
pub struct Wheel {
    pub teeth: u32,
    pub shift: f64,
    pub pitch_radius: f64,
    pub base_radius: f64,
    pub tip: f64,
    pub root: f64,
    /// Half the angle a tooth covers at the base circle.
    half_at_base: f64,
    /// How far the outline turns per mm of height, radians.
    pub turn_per_mm: f64,
}

#[derive(Clone, Debug)]
pub struct Mate {
    pub wheel: Wheel,
    pub distance: f64,
    /// The direction from the gear's axis to the mate's, radians.
    pub direction: f64,
    /// The turn about its own axis that lets its teeth into the gear's gaps, radians.
    pub phase: f64,
}

#[derive(Clone, Debug)]
pub struct Pair {
    pub gear: Wheel,
    pub mate: Option<Mate>,
}

enum Bad {
    Undercut(f64),
    Pointed,
    Gap,
    Shift,
}

fn involute(a: f64) -> f64 {
    a.tan() - a
}

impl Basis {
    fn new(o: &Options) -> Basis {
        let helix = if o.tooth == Tooth::Straight { 0.0 } else { o.helix_angle.to_radians() };
        let cos_helix = helix.cos();
        Basis {
            module: o.module,
            mt: o.module / cos_helix,
            at: (o.pressure_angle.to_radians().tan() / cos_helix).atan(),
            cos_helix,
            backlash: o.backlash,
        }
    }

    /// Whether a wheel comes out once nothing but the pressure angle and the teeth can spoil it.
    fn eased(&self, ring: bool, teeth: u32) -> bool {
        let plain = Basis { backlash: 0.0, ..*self };
        if ring {
            plain.wheel(true, teeth, 0.0, 0.0).is_ok()
        } else {
            plain.outer(teeth, true, 0.0, 0.0).is_ok()
        }
    }

    fn least_shift(&self, teeth: u32) -> f64 {
        1.0 - f64::from(teeth) * self.at.sin().powi(2) / (2.0 * self.cos_helix)
    }

    fn wheel(&self, ring: bool, teeth: u32, shift: f64, turn: f64) -> Result<Wheel, Bad> {
        let m = self.module;
        let r = self.mt * f64::from(teeth) / 2.0;
        let rb = r * self.at.cos();
        let (tip, mut root, play) = if ring {
            (r + m * (1.25 + shift), (r - m * (1.0 - shift)).max(rb), -self.backlash)
        } else {
            (r + m * (1.0 + shift), r - m * (1.25 - shift), self.backlash)
        };
        // A radial line this short would be under the kernel's tolerance.
        if (root - rb).abs() < 1e-4 * m {
            root = rb;
        }
        if !(root > 0.0 && tip > root.max(rb) + 0.1 * m) {
            return Err(Bad::Shift);
        }
        let thickness = PI * self.mt / 2.0 + 2.0 * shift * m * self.at.tan() - play / 2.0;
        let w = Wheel {
            teeth,
            shift,
            pitch_radius: r,
            base_radius: rb,
            tip,
            root,
            half_at_base: thickness / (2.0 * r) + involute(self.at),
            turn_per_mm: turn / r,
        };
        let narrow = NARROWEST_TIP * m;
        let at_tip = 2.0 * tip * w.half_angle(tip);
        let at_root = 2.0 * root * (w.half_pitch() - w.half_angle(root));
        // The outline cut from a ring is its gaps, so there the two ends change places.
        let (tooth, gap) = if ring { (at_root, at_tip) } else { (at_tip, at_root) };
        if tooth < narrow {
            return Err(Bad::Pointed);
        }
        if gap < if ring { narrow } else { 1e-3 * m } {
            return Err(Bad::Gap);
        }
        Ok(w)
    }

    fn outer(&self, teeth: u32, auto_shift: bool, shift: f64, turn: f64) -> Result<Wheel, Bad> {
        let least = self.least_shift(teeth);
        if !auto_shift && shift < least {
            return Err(Bad::Undercut(least));
        }
        self.wheel(false, teeth, if auto_shift { shift.max(least) } else { shift }, turn)
    }
}

impl Wheel {
    fn half_pitch(&self) -> f64 {
        PI / f64::from(self.teeth)
    }

    fn roll(&self, radius: f64) -> f64 {
        ((radius / self.base_radius).powi(2) - 1.0).max(0.0).sqrt()
    }

    fn half_at_roll(&self, t: f64) -> f64 {
        self.half_at_base - (t - t.atan())
    }

    /// Half the angle a tooth covers at `radius`.
    pub fn half_angle(&self, radius: f64) -> f64 {
        self.half_at_roll(self.roll(radius))
    }

    /// The flank as radius and half angle, with the radius and half angle its root line ends at
    /// when the flank starts above the root.
    fn flank(&self) -> (Vec<P2>, Option<P2>) {
        let (t0, t1) = (self.roll(self.root), self.roll(self.tip));
        let points = (0..FLANK)
            .map(|i| t0 + (t1 - t0) * f64::from(i) / f64::from(FLANK - 1))
            .map(|t| (self.base_radius * (1.0 + t * t).sqrt(), self.half_at_roll(t)))
            .collect();
        (points, (self.root < self.base_radius).then(|| (self.root, self.half_at_roll(t0))))
    }

    /// The outline turned by `turn` radians, tooth 0 centered on it, as edges in order.
    pub fn outline(&self, turn: f64) -> Vec<Edge> {
        let (flank, foot) = self.flank();
        let half = self.half_pitch();
        let mut out = Vec::new();
        for k in 0..self.teeth {
            let mid = turn + 2.0 * half * f64::from(k);
            let next = if k + 1 == self.teeth { turn } else { mid + 2.0 * half };
            let up: Vec<P2> = flank.iter().map(|&(r, h)| at(r, mid - h)).collect();
            let down: Vec<P2> = flank.iter().rev().map(|&(r, h)| at(r, mid + h)).collect();
            if let Some((r, h)) = foot {
                out.push(Edge::Line(at(r, mid - h), up[0]));
            }
            let tip = Edge::Arc(up[up.len() - 1], at(self.tip, mid), down[0]);
            let low = down[down.len() - 1];
            out.extend([Edge::Curve(up), tip, Edge::Curve(down)]);
            let (r, h) = foot.unwrap_or(flank[0]);
            if foot.is_some() {
                out.push(Edge::Line(low, at(r, mid + h)));
            }
            out.push(Edge::Arc(at(r, mid + h), at(r, mid + half), at(r, next - h)));
        }
        out
    }
}

fn at(radius: f64, angle: f64) -> P2 {
    (radius * angle.cos(), radius * angle.sin())
}

pub enum Edge {
    Line(P2, P2),
    Arc(P2, P2, P2),
    Curve(Vec<P2>),
}

pub fn above_zero(what: &str, v: f64) -> Result<(), String> {
    if v > 0.0 && v.is_finite() {
        Ok(())
    } else {
        Err(format!("the {what} must be more than 0"))
    }
}

pub fn not_below_zero(what: &str, v: f64) -> Result<(), String> {
    if v >= 0.0 && v.is_finite() {
        Ok(())
    } else {
        Err(format!("the {what} must be 0 or more"))
    }
}

fn count(what: &str, v: f64, tooth: Tooth) -> Result<u32, String> {
    let n = v.round();
    if (v - n).abs() > 1e-9 || !v.is_finite() {
        return Err(format!("{what} must be a whole number of teeth"));
    }
    if n < f64::from(MIN_TEETH) || n > f64::from(MAX_TEETH) {
        return Err(format!("{what} must have {MIN_TEETH} to {MAX_TEETH} teeth"));
    }
    if tooth == Tooth::Herringbone && n > f64::from(MAX_HERRINGBONE_TEETH) {
        return Err(format!(
            "{what} can have at most {MAX_HERRINGBONE_TEETH} teeth as a herringbone, use helical for more"
        ));
    }
    Ok(n as u32)
}

fn two_up(v: f64) -> f64 {
    (v * 100.0 - 1e-9).ceil() / 100.0
}

fn refused(whose: &str, teeth: u32, bad: Bad, eased: bool, works: impl Fn(u32) -> bool) -> String {
    let what = match bad {
        Bad::Undercut(least) => {
            return format!(
                "{teeth} teeth would be undercut, turn on Avoid undercut or set the shift to {:.2} or more",
                two_up(least)
            )
        }
        Bad::Shift => return "the shift is too far from 0 for this many teeth, set it nearer 0".into(),
        Bad::Pointed => "teeth come to a point",
        Bad::Gap => "gaps between the teeth come to a point",
    };
    match (MIN_TEETH..=MAX_TEETH).find(|&n| works(n)) {
        Some(n) if n > teeth => format!("{whose} {what}, use {n} teeth or more"),
        Some(n) => format!("{whose} {what}, use {n} teeth or set the shift nearer 0"),
        None if eased => format!("{whose} {what}, use less backlash or set the shift nearer 0"),
        None => format!("{whose} {what}, use a lower pressure angle"),
    }
}

/// Two outer wheels at their working distance, their tips cut to keep the clearance.
struct Mesh {
    gear: Wheel,
    mate: Wheel,
    distance: f64,
    /// How many teeth touch at a time, on average.
    contact: f64,
}

impl Basis {
    /// None when the shift is too low for them to run together.
    fn mesh(&self, gear: &Wheel, mate: &Wheel, width: f64) -> Option<Mesh> {
        let sum = f64::from(gear.teeth + mate.teeth);
        let shifts = gear.shift + mate.shift;
        let working = involute(self.at) + 2.0 * shifts * self.at.tan() * self.cos_helix / sum;
        if working <= 1e-6 {
            return None;
        }
        let angle = angle_of(working);
        let plain = gear.pitch_radius + mate.pitch_radius;
        let distance = plain * self.at.cos() / angle.cos();
        // Shifted teeth move out by more than the axes move apart, which would use up the clearance at the roots.
        let excess = (shifts * self.module - (distance - plain)).max(0.0);
        let path = distance * angle.sin();
        let cut = |w: &Wheel| {
            let tip = w.tip - excess;
            (tip > w.root.max(w.base_radius) + 0.1 * self.module).then(|| Wheel { tip, ..w.clone() })
        };
        let (gear, mate) = (cut(gear)?, cut(mate)?);
        let reach = |w: &Wheel| (w.base_radius * w.roll(w.tip)).min(path);
        let across = (reach(&gear) + reach(&mate) - path) / (PI * self.mt * self.at.cos());
        let along = width * gear.turn_per_mm.abs() / (2.0 * gear.half_pitch());
        Some(Mesh { contact: across + along, gear, mate, distance })
    }
}

/// Whether the corner of a pinion's tooth is still inside the ring's tooth where the two tip circles cross.
fn catches(ring: &Wheel, pinion: &Wheel, module: f64) -> bool {
    let (a, r, p) = (ring.pitch_radius - pinion.pitch_radius, ring.root, pinion.tip);
    let at_pinion = ((r * r - p * p - a * a) / (2.0 * a * p)).clamp(-1.0, 1.0).acos();
    let at_ring = ((r * r + a * a - p * p) / (2.0 * a * r)).clamp(-1.0, 1.0).acos();
    let gap = (at_pinion - pinion.half_angle(p)) * f64::from(pinion.teeth) / f64::from(ring.teeth);
    r * (at_ring - gap - ring.half_angle(r)) > 1e-3 * module
}

/// The greatest width at which these twisted wheels still build in time. A ring counts double for its cut.
fn widest(wheels: &[(f64, &Wheel)]) -> f64 {
    let (mut square, mut plain) = (0.0, 0.0);
    for (weight, w) in wheels {
        let per_mm = w.turn_per_mm.abs().to_degrees() / STEP_DEGREES;
        let teeth = weight * f64::from(w.teeth);
        square += teeth * per_mm * per_mm;
        plain += teeth * LOFT_FIXED * per_mm;
    }
    ((plain * plain + 4.0 * square * MOST_LOFT).sqrt() - plain) / (2.0 * square)
}

/// The working pressure angle, from its involute.
fn angle_of(involute_of: f64) -> f64 {
    // inv(a) > a^3 / 3, so this start is above the answer and Newton comes down to it without overshooting.
    let mut a = (3.0 * involute_of).cbrt();
    for _ in 0..50 {
        let step = (involute(a) - involute_of) / a.tan().powi(2);
        a -= step;
        if step.abs() < 1e-15 {
            break;
        }
    }
    a
}

pub fn pair(o: &Options) -> Result<Pair, String> {
    let pair = shaped(o)?;
    if o.tooth == Tooth::Helical {
        let mut wheels = vec![(if o.ring { 2.0 } else { 1.0 }, &pair.gear)];
        wheels.extend(pair.mate.iter().map(|m| (1.0, &m.wheel)));
        let most = (widest(&wheels) * 10.0).floor() / 10.0;
        if o.width > most {
            let what = if pair.mate.is_some() { "this helical pair" } else { "this helical gear" };
            return Err(format!("{what} can be at most {most} mm wide, make it narrower or lower the helix angle"));
        }
    }
    Ok(pair)
}

fn shaped(o: &Options) -> Result<Pair, String> {
    above_zero("module", o.module)?;
    above_zero("width", o.width)?;
    not_below_zero("backlash", o.backlash)?;
    if !(10.0..=35.0).contains(&o.pressure_angle) {
        return Err("the pressure angle must be 10 to 35 degrees".into());
    }
    if o.tooth != Tooth::Straight && !(o.helix_angle > 0.0 && o.helix_angle <= 45.0) {
        return Err("the helix angle must be above 0 and at most 45 degrees".into());
    }
    if !o.shift.is_finite() {
        return Err("the shift must be a number".into());
    }
    if o.ring {
        above_zero("rim", o.rim)?;
    }
    if o.tooth == Tooth::Herringbone {
        let widest = MAX_HERRINGBONE_WIND * 2.0 * PI * o.module / o.helix_angle.to_radians().sin();
        if o.width > widest {
            let widest = (widest * 10.0).floor() / 10.0;
            return Err(format!(
                "a herringbone of this helix angle can be at most {widest} mm wide, make it narrower or lower the angle"
            ));
        }
    }
    let teeth = count("the gear", o.teeth, o.tooth)?;
    let mate = match o.mate {
        Some((n, direction)) if direction.is_finite() => Some((count("the mate", n, o.tooth)?, direction.to_radians())),
        Some(_) => return Err("the mate's angle must be a number".into()),
        None => None,
    };

    let b = Basis::new(o);
    let turn = match (o.tooth, o.left_hand) {
        (Tooth::Straight, _) => 0.0,
        (_, false) => o.helix_angle.to_radians().tan(),
        (_, true) => -o.helix_angle.to_radians().tan(),
    };
    let the_mate = |auto_from: f64, turn: f64| -> Result<Option<(Wheel, f64)>, String> {
        let Some((n, direction)) = mate else { return Ok(None) };
        let make = |n: u32| b.outer(n, true, auto_from, turn);
        make(n)
            .map(|w| Some((w, direction)))
            .map_err(|bad| refused("the mate's", n, bad, b.eased(false, n), |k| make(k).is_ok()))
    };

    if o.ring {
        if let Some((n, _)) = mate {
            if teeth < n + RING_LEAD {
                return Err(format!(
                    "a ring needs at least {RING_LEAD} teeth more than the gear inside it, use {} or more",
                    n + RING_LEAD
                ));
            }
        }
        // The pinion decides the shift of both, equal shifts keep the distance at the plain r2 - r1.
        let pinion = the_mate(o.shift, turn)?;
        let shift = pinion.as_ref().map_or(o.shift, |(w, _)| w.shift);
        let make = |n: u32| b.wheel(true, n, shift, turn);
        let gear =
            make(teeth).map_err(|bad| refused("the ring's", teeth, bad, b.eased(true, teeth), |k| make(k).is_ok()))?;
        if let Some((w, _)) = &pinion {
            if catches(&gear, w, o.module) {
                let clear = |n: &u32| make(*n).is_ok_and(|ring| !catches(&ring, w, o.module));
                let what = "the mate's teeth would catch on the ring's, use";
                return Err(match (teeth + 1..=MAX_TEETH).find(clear) {
                    Some(n) => format!("{what} {n} teeth or more for the ring or a higher pressure angle"),
                    None => format!("{what} a higher pressure angle or fewer teeth for the mate"),
                });
            }
        }
        let mate = pinion.map(|(wheel, direction)| Mate {
            distance: gear.pitch_radius - wheel.pitch_radius,
            phase: direction * (1.0 - f64::from(gear.teeth) / f64::from(wheel.teeth)),
            direction,
            wheel,
        });
        return Ok(Pair { gear, mate });
    }

    let make = |n: u32, shift: f64| b.outer(n, o.auto_shift, shift, turn);
    let gear = make(teeth, o.shift)
        .map_err(|bad| refused("the", teeth, bad, b.eased(false, teeth), |k| make(k, o.shift).is_ok()))?;
    let Some((wheel, direction)) = the_mate(0.0, -turn)? else { return Ok(Pair { gear, mate: None }) };
    // Each half of a herringbone hands over on its own.
    let twist = if o.tooth == Tooth::Herringbone { o.width / 2.0 } else { o.width };
    let Some(mesh) = b.mesh(&gear, &wheel, twist) else {
        return Err("the shift is too low for the mate to fit, set it nearer 0".into());
    };
    if mesh.contact < 1.0 {
        let holds = |n: u32, shift: f64| {
            make(n, shift).is_ok_and(|g| b.mesh(&g, &wheel, twist).is_some_and(|m| m.contact >= 1.0))
        };
        let what = "the teeth would lose contact before the next ones meet,";
        return Err(if o.shift != 0.0 && holds(teeth, 0.0) {
            format!("{what} set the shift nearer 0")
        } else if turn != 0.0 {
            let least =
                o.width + (1.0 - mesh.contact) * o.width / twist * 2.0 * gear.half_pitch() / gear.turn_per_mm.abs();
            format!("{what} make the gears {} mm wide or more", (least * 10.0 - 1e-9).ceil() / 10.0)
        } else if let Some(n) = (teeth + 1..=MAX_TEETH).find(|&n| holds(n, o.shift)) {
            format!("{what} use {n} teeth or more for the gear")
        } else {
            format!("{what} use more teeth or a higher pressure angle")
        });
    }
    let ratio = f64::from(mesh.gear.teeth) / f64::from(mesh.mate.teeth);
    let mate = Mate {
        distance: mesh.distance,
        phase: direction * (1.0 + ratio) + PI + mesh.mate.half_pitch(),
        direction,
        wheel: mesh.mate,
    };
    Ok(Pair { gear: mesh.gear, mate: Some(mate) })
}

/// A shaft's hole: its radius, and how far from the axis a D shaft's flat is.
#[derive(Clone, Copy, Debug)]
pub struct Bore {
    pub radius: f64,
    pub flat: Option<f64>,
}

/// None for no hole. `clearance` is on the diameter.
pub fn bore(diameter: f64, clearance: f64, flat_depth: f64) -> Result<Option<Bore>, String> {
    not_below_zero("bore", diameter)?;
    not_below_zero("bore clearance", clearance)?;
    not_below_zero("flat depth", flat_depth)?;
    if diameter == 0.0 {
        return Ok(None);
    }
    if flat_depth >= diameter / 2.0 {
        return Err("the flat depth must be less than half the bore".into());
    }
    let radius = (diameter + clearance) / 2.0;
    Ok(Some(Bore { radius, flat: (flat_depth > 0.0).then_some(radius - flat_depth) }))
}

/// Refuses a hole that leaves too little material inside `radius`.
pub fn bore_fits(bore: &Bore, clearance: f64, radius: f64, whose: &str) -> Result<(), String> {
    if radius - bore.radius >= MIN_WALL - 1e-9 {
        return Ok(());
    }
    let most = ((2.0 * (radius - MIN_WALL) - clearance) * 100.0 + 1e-6).floor() / 100.0;
    Err(if most > 0.0 {
        format!("the bore leaves {whose} less than {MIN_WALL} mm under the teeth, make it {most} mm or less")
    } else {
        format!("{whose} is too small for a bore, set the bore to 0")
    })
}

/// The hole for the shaft, and the clearance it was given.
pub struct Shaft {
    pub bore: Option<Bore>,
    clearance: f64,
}

impl Shaft {
    pub fn read(f: &impl Read) -> Result<Shaft, String> {
        let clearance = f.num("boreClearance", 0.2)?;
        Ok(Shaft { bore: bore(f.num("bore", 0.0)?, clearance, f.num("flatDepth", 0.0)?)?, clearance })
    }

    /// Whether the hole leaves enough of a part whose solid middle has `radius`.
    pub fn fits(&self, radius: f64, whose: &str) -> Result<(), String> {
        self.bore.map_or(Ok(()), |b| bore_fits(&b, self.clearance, radius, whose))
    }
}

/// A gear step's options, its wheels and its hole, refused when any of them cannot be built.
pub fn read(f: &impl Read) -> Result<(Options, Pair, Shaft), String> {
    let o = Options::read(f)?;
    let pair = pair(&o)?;
    let shaft = Shaft::read(f)?;
    if !o.ring {
        shaft.fits(pair.gear.root, "the gear")?;
    }
    if let Some(m) = &pair.mate {
        shaft.fits(m.wheel.root, "the mate")?;
    }
    Ok((o, pair, shaft))
}
