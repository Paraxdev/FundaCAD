//! What a refused blend answers with: the size that fits is searched at once, or left to a later build, and one a
//! full build found is held.

use std::cell::Cell;
use std::sync::Mutex;

use fundacad_core::schema::{OneOrMany, Selector};
use opencascade::primitives::Shape;
use opencascade::progress::ProgressRange;
use opencascade::shape_io::BrepWriteOptions;
use serde_json::Value;

use crate::builder::{Ctx, FResult, Fail};
use crate::kernel;

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq)]
enum Search {
    Now,
    Later,
    Owed,
}

thread_local! {
    static SEARCH: Cell<Search> = const { Cell::new(Search::Now) };
}

struct Outer(Search);

impl Drop for Outer {
    fn drop(&mut self) {
        SEARCH.set(self.0);
    }
}

/// Runs `f`, its searches for a size that fits left out when `later`, and says whether it left one out.
pub fn searching<T>(later: bool, f: impl FnOnce() -> T) -> (T, bool) {
    let _outer = Outer(SEARCH.replace(if later { Search::Later } else { Search::Now }));
    let out = f();
    (out, SEARCH.get() == Search::Owed)
}

pub(super) fn later() -> bool {
    SEARCH.get() != Search::Now
}

/// True when the search about to run is left out, which the refusal then owes.
pub(super) fn owe() -> bool {
    if later() {
        SEARCH.set(Search::Owed);
    }
    later()
}

/// True when this blend has left a search out, so what it says of a size is not known yet.
pub(super) fn owed() -> bool {
    SEARCH.get() == Search::Owed
}

/// The refusals full builds ended with, so a build that runs an unchanged one again does not search again.
pub(super) static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());
const HELD_MOST: usize = 32;

pub(super) struct Held {
    pub key: String,
    bodies: String,
    pub message: String,
    code: Option<&'static str>,
    diagnostics: Vec<Value>,
}

/// The next build tries every held blend again.
pub(crate) fn forget() {
    if let Ok(mut v) = HELD.lock() {
        v.clear();
    }
}

/// Runs one blend feature, or refuses it as the last full build did when `key` and the bodies it blends are the same.
pub(super) fn held(
    ctx: &mut Ctx,
    key: &str,
    sels: &OneOrMany<Selector>,
    label: &str,
    run: impl FnOnce(&mut Ctx) -> FResult,
) -> FResult {
    let Ok(groups) = crate::select::group_by_body(ctx, sels, label) else { return run(ctx) };
    let names: Vec<&str> = groups.iter().map(|(i, _)| ctx.bodies[*i].name.as_str()).collect();
    let key = format!("{key}|{}", names.join("|"));
    let known = HELD.lock().is_ok_and(|v| v.iter().any(|h| h.key == key));
    // A build that fails raises tolerances in place, so the bodies are copied before it.
    let before: Option<Vec<Shape>> = (known || !later())
        .then(|| groups.iter().map(|(i, _)| kernel::copy_topology_unlisted(ctx.bodies[*i].shape()).ok()).collect())
        .flatten();
    if let Some(bodies) = before.as_ref().filter(|_| known).and_then(|b| digest(b)) {
        if let Ok(v) = HELD.lock() {
            if let Some(h) = v.iter().find(|h| h.key == key && h.bodies == bodies) {
                ctx.diagnostics.extend(h.diagnostics.iter().cloned());
                return Err(Fail::Value { message: h.message.clone(), code: h.code });
            }
        }
    }
    let said = ctx.diagnostics.len();
    let out = run(ctx);
    if let (Err(Fail::Value { message, code }), Some(before), false) = (&out, &before, later()) {
        if let (Some(bodies), false) = (digest(before), crate::cancel::requested()) {
            if let Ok(mut v) = HELD.lock() {
                if v.len() >= HELD_MOST {
                    v.remove(0);
                }
                let diagnostics = ctx.diagnostics[said..].to_vec();
                v.push(Held { key, bodies, message: message.clone(), code: *code, diagnostics });
            }
        }
    }
    out
}

fn digest(bodies: &[Shape]) -> Option<String> {
    let options = BrepWriteOptions { with_triangles: false, with_normals: false, version: 0 };
    let bytes: Option<Vec<Vec<u8>>> =
        bodies.iter().map(|b| b.to_brep_bytes(options, &ProgressRange::detached()).ok()).collect();
    let bytes = bytes?;
    Some(crate::cache::keys::hash_hex(&bytes.iter().map(Vec::as_slice).collect::<Vec<_>>()))
}
