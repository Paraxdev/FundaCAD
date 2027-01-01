//! The shadow catcher the user put somewhere, kept in the document under `renderCatcher`. Without one the floor lies
//! under the model and follows it.

#[cfg(test)]
#[path = "catcher_tests.rs"]
mod tests;

use fundacad_client::Doc;
use gpui::Context;
use serde_json::{json, Value};

use super::studio_look::{floor_of, Place};
use super::Viewport;
use crate::i18n::t;

pub const KEY: &str = "renderCatcher";
/// Millimetres, the furthest a catcher lies from the origin and its smallest and largest side.
pub const FAR: f64 = 1e6;
pub const SIDE: (f64, f64) = (1.0, 1e6);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Catcher {
    /// Its middle, millimetres.
    pub position: [f64; 3],
    /// The side of the square.
    pub size: f64,
}

impl Catcher {
    pub fn place(self) -> Place {
        let [x, y, z] = self.position.map(|v| v as f32);
        Place { centre: [x, y], z, extent: self.size as f32 }
    }
}

/// The document's own catcher, None for the floor under the model and for an entry that is none.
pub fn read(doc: &Doc) -> Option<Catcher> {
    let e = doc.get(KEY)?.as_object()?;
    let at: Vec<f64> = e.get("position")?.as_array()?.iter().filter_map(Value::as_f64).collect();
    let size = e.get("size")?.as_f64()?;
    let [x, y, z] = at[..] else { return None };
    Some(Catcher { position: [x, y, z].map(|v| v.clamp(-FAR, FAR)), size: size.clamp(SIDE.0, SIDE.1) })
}

pub fn write(doc: &mut Doc, catcher: Option<Catcher>) {
    let Some(c) = catcher else {
        doc.remove(KEY);
        return;
    };
    let entry = doc.entry(KEY).or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    // Keys this build does not know, written by a newer one, stay.
    let e = entry.as_object_mut().expect("an object");
    e.insert("position".into(), json!(c.position));
    e.insert("size".into(), json!(c.size));
}

impl Viewport {
    pub fn catcher(&self) -> Option<Catcher> {
        self.doc().and_then(read)
    }

    /// Where the floor under the model lies now, for a catcher that starts there.
    pub fn catcher_under_model(&self) -> Catcher {
        let tenth = |v: f32| (f64::from(v) * 10.0).round() / 10.0;
        match self.scene.aabb().and_then(|(lo, hi)| floor_of(lo, hi)) {
            Some(f) => Catcher {
                position: [tenth(f.centre[0]), tenth(f.centre[1]), (f64::from(f.z) * 1e3).round() / 1e3],
                size: tenth(f.extent).clamp(SIDE.0, SIDE.1),
            },
            None => Catcher { position: [0.0; 3], size: 100.0 },
        }
    }

    /// Puts the catcher somewhere, or back under the model for None, as one undo step.
    pub fn set_catcher(&mut self, catcher: Option<Catcher>, cx: &mut Context<Self>) {
        if self.catcher() == catcher {
            return;
        }
        let edited = self.edit_step(None, Some(t("render.undo.catcher")), move |d| Ok(write(d, catcher)), cx);
        if let Err(why) = edited {
            log::info!("the shadow catcher was not changed: {why}");
        }
    }
}
