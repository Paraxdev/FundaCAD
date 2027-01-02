//! A large rebuild streams in: each chunk's scene bodies build off the UI thread and join the scene as they land, and
//! the mesh commits once every body it adds is built, as FC1's ProgressiveModel did.

use std::sync::Arc;
use std::time::Instant;

use fundacad_client::Mesh as EngineMesh;
use gpui::{AppContext as _, Context};

use super::scene::{self, Body, Scene};
use super::visible::shown;
use super::Viewport;

#[derive(Default)]
pub(super) struct Stream {
    pub token: u64,
    pub revision: u64,
    /// Bodies handed to build threads and not yet in the scene.
    pub pending: Vec<Arc<Body>>,
    pub building: usize,
    pub held: Option<Arc<EngineMesh>>,
    pub began: Option<Instant>,
    pub first_shown: bool,
}

#[derive(Debug, PartialEq)]
pub(super) enum OnMesh {
    Apply,
    Wait,
    Build(Vec<Arc<Body>>),
}

/// The bodies of `bodies` neither in `scene` nor already building.
pub(super) fn fresh(scene: &Scene, pending: &[Arc<Body>], bodies: &[Arc<Body>]) -> Vec<Arc<Body>> {
    bodies.iter().filter(|b| !scene.holds(b) && !pending.iter().any(|p| Arc::ptr_eq(p, b))).cloned().collect()
}

/// What a mesh of `revision` does when `streaming` is the revision and build count of the stream in flight, if any.
pub(super) fn on_mesh(streaming: Option<(u64, usize)>, revision: u64, fresh: Vec<Arc<Body>>) -> OnMesh {
    let waiting = streaming.is_some_and(|(r, building)| r == revision && building > 0);
    let triangles: usize = fresh.iter().map(|b| b.indices.len() / 3).sum();
    if !fresh.is_empty() && (waiting || triangles >= scene::PARALLEL_FROM) {
        OnMesh::Build(fresh)
    } else if waiting {
        OnMesh::Wait
    } else {
        OnMesh::Apply
    }
}

impl Viewport {
    fn stream_for(&mut self, revision: u64) -> &mut Stream {
        if self.stream.as_ref().is_none_or(|s| s.revision != revision) {
            self.win.stream_token += 1;
            self.stream = Some(Stream {
                token: self.win.stream_token,
                revision,
                began: Some(Instant::now()),
                ..Default::default()
            });
        }
        self.stream.as_mut().expect("set above")
    }

    pub(super) fn stream_partial(&mut self, revision: u64, bodies: Vec<Arc<Body>>, cx: &mut Context<Self>) {
        if self.build_seen.built.is_some_and(|b| b >= revision) {
            return;
        }
        let bodies = shown(self.doc(), &bodies);
        let pending = self.stream.as_ref().filter(|s| s.revision == revision).map_or(&[][..], |s| &s.pending[..]);
        let fresh = fresh(&self.scene, pending, &bodies);
        if !fresh.is_empty() {
            self.stream_build(revision, fresh, cx);
        }
    }

    /// Whether `mesh` waits for its bodies to build before it commits.
    pub(super) fn stream_hold(&mut self, mesh: &Arc<EngineMesh>, cx: &mut Context<Self>) -> bool {
        let streaming = self.stream.as_ref().map(|s| (s.revision, s.building));
        let pending = self.stream.as_ref().filter(|s| s.revision == mesh.revision).map_or(&[][..], |s| &s.pending[..]);
        let fresh = fresh(&self.scene, pending, &shown(self.doc(), &mesh.bodies));
        match on_mesh(streaming, mesh.revision, fresh) {
            OnMesh::Apply => {
                self.stream = None;
                false
            }
            OnMesh::Wait => {
                self.stream_for(mesh.revision).held = Some(mesh.clone());
                true
            }
            OnMesh::Build(fresh) => {
                self.stream_build(mesh.revision, fresh, cx);
                self.stream_for(mesh.revision).held = Some(mesh.clone());
                true
            }
        }
    }

    /// A rebuild that failed, stopped or was replaced drops what it streamed, an older one too unless its mesh is here.
    pub(super) fn stream_drop(&mut self, revision: Option<u64>) {
        let over = |s: &Stream, r| r == s.revision || r > s.revision && s.held.is_none();
        if self.stream.as_ref().is_some_and(|s| revision.is_none_or(|r| over(s, r))) {
            self.stream = None;
            self.scene.unstash();
            self.show_built();
        }
    }

    fn stream_build(&mut self, revision: u64, bodies: Vec<Arc<Body>>, cx: &mut Context<Self>) {
        let stream = self.stream_for(revision);
        stream.pending.extend(bodies.iter().cloned());
        stream.building += 1;
        let token = stream.token;
        cx.spawn(async move |this, cx| {
            let built = cx.background_spawn(async move { scene::build_all(bodies) }).await;
            this.update(cx, |v, cx| {
                let began = Instant::now();
                v.stream_built(token, built, cx);
                if began.elapsed().as_millis() >= super::SLOW_MS {
                    log::info!("slow stream join {:.0} ms", began.elapsed().as_secs_f64() * 1000.0);
                }
            })
            .ok();
        })
        .detach();
    }

    fn stream_built(&mut self, token: u64, built: Vec<scene::SceneBody>, cx: &mut Context<Self>) {
        let Some(stream) = self.stream.as_mut().filter(|s| s.token == token) else { return };
        stream.building -= 1;
        stream.pending.retain(|p| !built.iter().any(|b| Arc::ptr_eq(&b.source, p)));
        if !stream.first_shown && !built.is_empty() {
            stream.first_shown = true;
            let since = stream.began.map_or(0.0, |b| b.elapsed().as_secs_f64() * 1000.0);
            log::info!("first streamed body shown {since:.0} ms after the first chunk");
        }
        let done = stream.building == 0;
        let held = if done { stream.held.take() } else { None };
        self.scene.append_or_stash(built);
        self.scene.warm_trees();
        if let Some(mesh) = held {
            self.stream = None;
            self.apply_mesh(mesh, cx);
            self.next_pull_go(cx);
        }
        cx.notify();
    }
}
