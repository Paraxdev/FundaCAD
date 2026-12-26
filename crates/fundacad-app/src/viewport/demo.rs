//! Pushes that run by themselves. FUNDA_PUSH_DEMO=<mm> pushes a cap, FUNDA_PUSH_FEATURE=<id> picks its feature (else
//! the latest pushable one), FUNDA_PUSH_PREVIEW_ONLY=1 sends nothing and holds the stretched cap for screenshots,
//! FUNDA_PUSH_UNDO=1 pushes again and undoes once, which must bring back the first start, FUNDA_PUSH_PRESS=1 press pulls
//! a flat face whose feature does not push (with UNDO the second drag edits that press-pull and the undo takes it out),
//! FLIP=1 flips its chip, PIN=1 pins it, NORMAL=<x>,<y>,<z> takes only a face facing that way.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use glam::Vec3;
use gpui::{AsyncApp, WeakEntity};

use super::pick::Hit;
use super::{drag, Viewport};
use crate::plastic::{self, Grip};

const FRAME: Duration = Duration::from_millis(16);
const DRAG: Duration = Duration::from_secs(2);
const SETTLE_LIMIT: Duration = Duration::from_secs(60);
const HOLD: Duration = Duration::from_secs(4);

pub fn travel() -> Option<f64> {
    std::env::var("FUNDA_PUSH_DEMO").ok()?.parse().ok()
}

pub async fn run(this: WeakEntity<Viewport>, cx: &mut AsyncApp, travel: f64) {
    let wanted = std::env::var("FUNDA_PUSH_FEATURE").ok();
    let preview_only = std::env::var_os("FUNDA_PUSH_PREVIEW_ONLY").is_some();
    let press = std::env::var_os("FUNDA_PUSH_PRESS").is_some();
    let Some(first) = push(&this, cx, travel, wanted.as_deref(), preview_only, press).await else { return };
    if std::env::var_os("FUNDA_PUSH_FLIP").is_some() {
        flip(&this, cx).await;
        return;
    }
    if std::env::var_os("FUNDA_PUSH_PIN").is_some() {
        cx.background_executor().timer(HOLD).await;
        let pinned = this.update(cx, |v, cx| {
            v.pin_chip(cx);
            v.prompt()
        });
        log::info!("demo: pinned, status {pinned:?}");
        return;
    }
    if std::env::var_os("FUNDA_PUSH_UNDO").is_none() {
        return;
    }
    let again = if press { Some(first.feature.as_str()) } else { wanted.as_deref() };
    if push(&this, cx, travel, again, false, false).await.is_none() {
        return;
    }
    if this.update(cx, |v, cx| v.undo(cx)).is_err() {
        return;
    }
    let began = Instant::now();
    while began.elapsed() < SETTLE_LIMIT {
        cx.background_executor().timer(FRAME).await;
        let Ok(now) = this.update(cx, |v, _| {
            let back = match press {
                true => v.doc().is_some_and(|d| {
                    !d["features"]
                        .as_array()
                        .is_some_and(|fs| fs.iter().any(|f| f["id"].as_str() == Some(&first.feature)))
                }),
                false => {
                    v.candidate(wanted.as_deref(), false).is_some_and(|(_, g)| (g.start - first.start).abs() < 1e-9)
                }
            };
            back.then(|| v.can_undo())
        }) else {
            return;
        };
        if let Some(more) = now {
            log::info!("demo: one undo took both drags of {} back, more to undo: {more}", first.label());
            return;
        }
    }
    log::error!("demo: one undo did not take both drags of {} back", first.label());
}

/// FUNDA_MEASURE_DEMO=gap|round|angle, see `demo_probes`.
pub fn measure_mode() -> Option<String> {
    std::env::var("FUNDA_MEASURE_DEMO").ok()
}

/// Picks faces for Measure once the first mesh is in, and pins what they measure with FUNDA_MEASURE_PIN.
pub async fn measure(this: WeakEntity<Viewport>, cx: &mut AsyncApp, mode: String) {
    loop {
        cx.background_executor().timer(FRAME).await;
        match this.update(cx, |v, _| v.rebuild_ms.is_some() && v.win.bounds.size.width.as_f32() > 0.0) {
            Ok(true) => break,
            Ok(false) => {}
            Err(_) => return,
        }
    }
    let Ok(said) = this.update(cx, |v, cx| {
        v.demo_probes(&mode, cx);
        v.measure_pin()
    }) else {
        return;
    };
    log::info!("demo: measure {mode} can pin {said:?}");
    if std::env::var_os("FUNDA_MEASURE_PIN").is_none() {
        return;
    }
    cx.background_executor().timer(HOLD).await;
    let status = this.update(cx, |v, cx| {
        v.pin_measure(cx);
        v.prompt()
    });
    log::info!("demo: pinned, status {status:?}");
}

/// Flips the settled drag's chip and waits for the flipped document's mesh.
async fn flip(this: &WeakEntity<Viewport>, cx: &mut AsyncApp) {
    let Ok(said) = this.update(cx, |v, _| v.chip_text()) else { return };
    log::info!("demo: chip reads {said:?}");
    cx.background_executor().timer(HOLD).await;
    let Ok(flipped) = this.update(cx, |v, cx| {
        v.flip_chip(cx);
        let ids = v.doc().and_then(|d| d["features"].as_array().cloned()).unwrap_or_default();
        let ids: Vec<String> = ids.iter().filter_map(|f| f["id"].as_str().map(str::to_owned)).collect();
        (v.chip_text(), ids.join(" "))
    }) else {
        return;
    };
    log::info!("demo: flipped, chip reads {:?}, features {}", flipped.0, flipped.1);
}

/// Pushes the candidate cap by `travel` and waits for it to settle. The grip it pushed.
async fn push(
    this: &WeakEntity<Viewport>,
    cx: &mut AsyncApp,
    travel: f64,
    wanted: Option<&str>,
    preview_only: bool,
    press: bool,
) -> Option<Grip> {
    let found = loop {
        cx.background_executor().timer(FRAME).await;
        let Ok(state) = this.update(cx, |v, _| {
            (v.rebuild_ms.is_some() && v.push.is_none() && v.win.bounds.size.width.as_f32() > 0.0)
                .then(|| v.candidate(wanted, press))
        }) else {
            return None;
        };
        if let Some(found) = state {
            break found;
        }
    };
    let Some((hit, grip)) = found else {
        log::error!("demo: no pushable cap");
        return None;
    };
    let end = grip.value(travel as f32);
    log::info!("demo: pushing {} from {} to {end} over {} ms", grip.label(), grip.start, DRAG.as_millis());
    if !this
        .update(cx, |v, cx| {
            let ok = v.begin(hit, grip.clone(), 0.0);
            cx.notify();
            ok
        })
        .unwrap_or(false)
    {
        log::error!("demo: the cap plane was not found");
        return None;
    }
    let began = Instant::now();
    loop {
        cx.background_executor().timer(FRAME).await;
        let t = (began.elapsed().as_secs_f64() / DRAG.as_secs_f64()).min(1.0);
        let value = grip.value((travel * t) as f32);
        let sent = this.update(cx, |v, cx| match (&mut v.push, preview_only) {
            (Some(p), true) => {
                p.value = value;
                cx.notify();
            }
            _ => v.set_value(value, cx),
        });
        if sent.is_err() {
            return None;
        }
        if t >= 1.0 {
            break;
        }
    }
    if preview_only {
        log::info!("demo: holding the preview");
        cx.background_executor().timer(HOLD).await;
    }
    let released = Instant::now();
    log::info!("demo: released at {end:.1}");
    let _ = this.update(cx, |v, cx| v.release(cx));
    while released.elapsed() < SETTLE_LIMIT {
        cx.background_executor().timer(FRAME).await;
        match this.update(cx, |v, _| v.push.is_none()) {
            Ok(true) => {
                log::info!("demo: settled {} ms after release", released.elapsed().as_millis());
                return Some(grip);
            }
            Ok(false) => {}
            Err(_) => return None,
        }
    }
    log::error!("demo: not settled {} s after release", SETTLE_LIMIT.as_secs());
    None
}

impl Viewport {
    /// Measure's picks for `mode` on the first body: `gap` its top and bottom, `round` a round face, `angle` its top
    /// and a wall.
    pub(crate) fn demo_probes(&mut self, mode: &str, cx: &mut gpui::Context<Self>) {
        use crate::inspect::measure;
        self.open_card(Some(super::inspecting::Card::Measure), cx);
        let Some(body) = self.scene.bodies.first() else { return };
        let mut faces: Vec<u32> = body.vertices.iter().map(|v| v.face).collect();
        faces.sort_unstable();
        faces.dedup();
        let probes: Vec<(u32, measure::Probe)> = faces
            .into_iter()
            .filter_map(|f| Some((f, measure::face_probe(measure::face_triangles(body, f))?)))
            .collect();
        let facing = |d: Vec3| probes.iter().find(|(_, p)| p.dir().dot(d) > 0.999).cloned();
        let picked = match mode {
            "round" => probes.iter().find(|(_, p)| measure::diameter(p).is_some()).cloned().into_iter().collect(),
            "angle" => [facing(Vec3::Z), facing(Vec3::X)].into_iter().flatten().collect(),
            _ => [facing(-Vec3::Z), facing(Vec3::Z)].into_iter().flatten().collect::<Vec<_>>(),
        };
        let id = body.source.id.clone();
        for (f, p) in picked {
            self.inspect.probes.push(p);
            self.inspect.probe_faces.push(Some((id.clone(), f)));
        }
        cx.notify();
    }

    /// The pushable cap of the latest feature (or `wanted`), as a hit at its centre. With `press`, a flat face that
    /// only press pulls.
    fn candidate(&self, wanted: Option<&str>, press: bool) -> Option<(Hit, Grip)> {
        let doc = &self.session.as_ref()?.doc;
        let order: Vec<&str> = doc
            .get("features")
            .and_then(|f| f.as_array())
            .map(|fs| fs.iter().filter_map(|f| f.get("id").and_then(|i| i.as_str())).collect())
            .unwrap_or_default();
        let facing = std::env::var("FUNDA_PUSH_NORMAL").ok().and_then(|v| {
            let n: Vec<f32> = v.split(',').filter_map(|c| c.trim().parse().ok()).collect();
            (n.len() == 3).then(|| Vec3::new(n[0], n[1], n[2]).normalize_or_zero())
        });
        let mut best: Option<(usize, Hit, Grip)> = None;
        let mut refused: std::collections::BTreeSet<(String, String)> = Default::default();
        for (bi, body) in self.scene.bodies.iter().enumerate() {
            // The centre of each face's first triangle, which lies on the face even where the face is concave.
            let mut faces: BTreeMap<u32, (Vec3, Vec3)> = BTreeMap::new();
            for tri in body.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| &body.vertices[i as usize]);
                faces.entry(a.face).or_insert(((a.position() + b.position() + c.position()) / 3.0, a.normal()));
            }
            for (face, (point, normal)) in faces {
                if facing.is_some_and(|n| normal.dot(n) < 0.99) {
                    continue;
                }
                let owner = body.owner(face);
                if (press && wanted.is_some_and(|w| Some(w) != owner)) || (!press && owner.is_none()) {
                    continue;
                }
                let faces = plastic::Faces { id: &body.source.id, owners: &body.source.face_owners };
                let grip = match press {
                    true => plastic::pick(doc, owner, faces, normal, point, drag::shape(body, face, normal, point))
                        .and_then(|g| if g.adds() { Ok(g) } else { Err("it pushes, no press pull".into()) }),
                    false => plastic::grip(doc, owner.unwrap_or_default(), faces, normal, point),
                };
                let grip = match grip {
                    Ok(grip) => grip,
                    Err(why) => {
                        refused.insert((owner.unwrap_or("?").to_string(), why));
                        continue;
                    }
                };
                // A cap a later fillet trimmed still pushes the feature that made it, so that is what FEATURE names.
                let made_by = if press { owner } else { Some(grip.feature.as_str()) };
                if !press && wanted.is_some_and(|w| Some(w) != made_by) {
                    continue;
                }
                let rank = order.iter().position(|id| Some(*id) == made_by).unwrap_or(0);
                if best.as_ref().is_none_or(|(r, ..)| rank > *r) {
                    best = Some((rank, Hit { body: bi, face, point, normal }, grip));
                }
            }
        }
        if best.is_none() {
            for (owner, why) in &refused {
                log::info!("demo: {owner}: {why}");
            }
            if let Some(m) = &self.message {
                log::info!("demo: the engine said {m}");
            }
        }
        best.map(|(_, hit, grip)| (hit, grip))
    }
}
