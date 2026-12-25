//! Which way a graphics card traces: with its ray queries, or with the tracer's own BVH once its rays drew the test
//! scene wrong. What works is remembered, so the next start goes straight to it.

use std::path::PathBuf;
use std::sync::Mutex;

/// Why a self check failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bad {
    /// It drew another picture than the reference.
    Drew(String),
    /// It never got to a picture.
    Stopped(String),
}

impl Bad {
    pub fn text(&self) -> &str {
        match self {
            Bad::Drew(why) | Bad::Stopped(why) => why,
        }
    }
}

/// What the ways ask of a tracer.
pub trait Card {
    fn uses_rays(&self) -> bool;
    /// Names the adapter, its driver and this build.
    fn key(&self) -> String;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Good,
    /// Its ray queries failed, a tracer made again takes the own BVH.
    Again(String),
    Bad(String),
}

/// The cards whose ray queries failed in this session.
#[derive(Default)]
pub struct Failed(Mutex<Vec<String>>);

impl Failed {
    pub const fn new() -> Self {
        Failed(Mutex::new(Vec::new()))
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|k| k == key)
    }

    fn add(&self, key: String) {
        let mut keys = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
}

pub struct Ways {
    failed: &'static Failed,
    dir: Option<PathBuf>,
    /// The card whose rays drew wrong and whose own BVH is not checked yet.
    pending: Option<String>,
}

impl Ways {
    pub fn new(failed: &'static Failed, dir: Option<PathBuf>) -> Self {
        Ways { failed, dir, pending: None }
    }

    pub fn judge<T: Card>(&mut self, t: &mut T, check: impl FnOnce(&mut T) -> Result<(), Bad>) -> Verdict {
        let bad = match check(t) {
            Ok(()) => {
                if let Some(key) = self.pending.take().filter(|_| !t.uses_rays()) {
                    self.keep(&key);
                }
                return Verdict::Good;
            }
            Err(bad) => bad,
        };
        if !t.uses_rays() {
            self.pending = None;
            return Verdict::Bad(bad.text().into());
        }
        let key = t.key();
        self.failed.add(key.clone());
        // A device lost or busy may do better next time, so only a wrong picture is remembered.
        self.pending = matches!(bad, Bad::Drew(_)).then_some(key);
        Verdict::Again(bad.text().into())
    }

    fn keep(&self, key: &str) {
        log::info!("tracer: path tracing runs with its own BVH on this card, also at the next start");
        if let Some(Err(e)) = self.dir.as_ref().map(|d| super::checked::remember_in(d, key, super::checked::OWN_BVH)) {
            log::warn!("tracer: the way that works was not saved, {e}");
        }
    }
}

/// Whether the card of this key is to trace with the own BVH.
pub fn avoids_rays(failed: &Failed, dir: Option<PathBuf>, key: &str) -> bool {
    failed.has(key) || dir.is_some_and(|d| super::checked::passed_in(&d, key, super::checked::OWN_BVH))
}
