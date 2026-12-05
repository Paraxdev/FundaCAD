//! The Verbose log's account of each rebuild: one line of where the time went, from the request to the GPU, and a
//! line per body. The line waits for the renderer to upload that build's scene, so it carries the GPU time too.

#[cfg(test)]
#[path = "build_log_tests.rs"]
mod tests;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fundacad_client::{Body, Mesh};

/// Checked before any formatting, so a run below Verbose pays nothing.
pub fn on() -> bool {
    log::log_enabled!(log::Level::Debug)
}

/// The scene revision a build's line waits on, and the line.
static PENDING: Mutex<Option<(u64, String)>> = Mutex::new(None);

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn kib(bytes: usize) -> f64 {
    bytes as f64 / 1024.0
}

pub fn body_bytes(b: &Body) -> usize {
    4 * (b.positions.len()
        + b.normals.as_ref().map_or(0, Vec::len)
        + b.indices.len()
        + b.face_ids.len()
        + b.edges.points.len()
        + b.edges.counts.len())
}

/// The stages of one build up to the scene, the GPU upload added by [`uploaded`].
pub fn stages(mesh: &Mesh, scene: Duration) -> String {
    let t = &mesh.timing;
    let engine = match (t.engine_build, t.engine_mesh) {
        (Some(b), Some(m)) => format!("engine build {:.1} ms, mesh {:.1} ms", ms(b), ms(m)),
        _ => "engine times not reported".to_string(),
    };
    format!(
        "build r{} {}: sent to first byte {:.1} ms ({engine}), {:.1} KiB in {} frames over {:.1} ms, decode {:.2} ms, \
         scene {:.1} ms, {} bodies ({} new), {} triangles, total {:.1} ms",
        mesh.revision,
        if t.full_send { "full" } else { "delta" },
        ms(t.first_byte),
        kib(t.bytes),
        t.frames,
        ms(t.transfer),
        ms(t.decode),
        ms(scene),
        mesh.bodies.len(),
        mesh.fresh,
        mesh.triangles(),
        ms(t.total),
    )
}

pub fn body_line(b: &Body) -> String {
    format!("body {} ({}): {} triangles, {:.1} KiB", b.name, b.id, b.indices.len() / 3, kib(body_bytes(b)))
}

/// Most body lines one build logs, so a large document does not crowd the log tail a problem report carries.
pub const BODY_LINES: usize = 20;

/// A line for each body new in this build, the bodies of `before` being the ones kept.
pub fn body_lines(mesh: &Mesh, before: &[Arc<Body>]) -> Vec<String> {
    let kept: HashSet<*const Body> = before.iter().map(Arc::as_ptr).collect();
    let fresh: Vec<&Arc<Body>> = mesh.bodies.iter().filter(|b| !kept.contains(&Arc::as_ptr(b))).collect();
    let mut lines: Vec<String> = fresh.iter().take(BODY_LINES).map(|b| body_line(b)).collect();
    if fresh.len() > BODY_LINES {
        lines.push(format!("and {} more new bodies", fresh.len() - BODY_LINES));
    }
    lines
}

/// Logs one build: its new bodies now and its stages once `scene_revision` is on the GPU. A build still waiting is
/// logged as it stands, without a GPU time.
pub fn hold(mesh: &Mesh, before: &[Arc<Body>], scene: Duration, scene_revision: u64) {
    for line in body_lines(mesh, before) {
        log::debug!("{line}");
    }
    let line = stages(mesh, scene);
    let before = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace((scene_revision, line));
    if let Some((_, line)) = before {
        log::debug!("{line}, gpu upload not reached");
    }
}

pub fn gpu_text(spent: Duration, bodies: usize, bytes: usize) -> String {
    format!("gpu upload {:.1} ms for {bodies} bodies ({:.1} KiB)", ms(spent), kib(bytes))
}

/// The renderer has `scene_revision` whole on the GPU.
pub fn uploaded(scene_revision: u64, spent: Duration, bodies: usize, bytes: usize) {
    let mut pending = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if pending.as_ref().is_some_and(|(r, _)| *r == scene_revision) {
        if let Some((_, line)) = pending.take() {
            log::debug!("{line}, {}", gpu_text(spent, bodies, bytes));
        }
    }
}
