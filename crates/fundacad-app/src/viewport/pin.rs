//! Pinning a size as a named parameter, from the drag chip or from Measure's picks.

use fundacad_client::Doc;
use gpui::*;

use super::Viewport;
use crate::i18n::{self, tr};
use crate::inspect::measure;
use crate::plastic::{pin, Faces};

impl Viewport {
    fn probe_face(&self, i: usize) -> Option<pin::Face<'_>> {
        let (body, face) = self.inspect.probe_faces.get(i)?.as_ref()?;
        let p = self.inspect.probes.get(i)?;
        let b = &self.scene.bodies[self.scene.body_index(body)?];
        Some(pin::Face {
            body: Faces { id: &b.source.id, owners: &b.source.face_owners },
            owner: b.owner(*face),
            normal: p.dir(),
            at: p.point(),
        })
    }

    /// What Measure's picks can pin, or why they cannot. None while there is nothing to say yet.
    pub fn measure_pin(&self) -> Option<Result<pin::Target, String>> {
        let doc = self.doc()?;
        let probes = &self.inspect.probes;
        let found = match probes.len() {
            1 => {
                let d = measure::diameter(&probes[0])?;
                let owner = self.probe_face(0)?.owner;
                pin::diameter(doc, owner, d as f64).ok_or_else(|| i18n::t("inspect.pin.noDiameter"))
            }
            2 => match (self.probe_face(0), self.probe_face(1)) {
                (Some(a), Some(b)) if a.normal.dot(b.normal).abs() < 0.999 => Err(i18n::t("inspect.pin.noAngle")),
                (Some(a), Some(b)) => {
                    let d = (b.at - a.at).dot(a.normal).abs() as f64;
                    pin::distance(doc, &a, &b, d).ok_or_else(|| i18n::t("inspect.pin.noDistance"))
                }
                _ => Err(i18n::t("inspect.pin.faces")),
            },
            _ => return None,
        };
        Some(found.and_then(|t| match t.driven_by(doc) {
            Some(name) => Err(tr!("inspect.pin.driven", name = name)),
            None => Ok(t),
        }))
    }

    pub fn pin_measure(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(t)) = self.measure_pin() {
            self.pin(&t, cx);
        }
    }

    /// Pins `t` as one undo step and says what it was named.
    pub(super) fn pin(&mut self, t: &pin::Target, cx: &mut Context<Self>) {
        let Some(mut doc) = self.doc().cloned() else { return };
        let pinned = pin::pin(&mut doc, t);
        let name = match pinned {
            Ok(name) => name,
            Err(e) => return self.say(e, cx),
        };
        let done = tr!("inspect.pin.done", name = name.as_str());
        let after: Doc = doc;
        let edited = self.edit_step(
            None,
            Some(tr!("inspect.pin.step", name = name.as_str())),
            move |d| {
                d.clone_from(&after);
                Ok(())
            },
            cx,
        );
        match edited {
            Ok(_) => self.say(done, cx),
            Err(e) => self.say(e, cx),
        }
    }
}
