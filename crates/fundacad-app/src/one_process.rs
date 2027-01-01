//! The engine inside the app, where the system allows no second process.

use std::sync::{Arc, Once};
use std::time::Duration;

use fundacad_engine::{Engine, EngineOptions, Outbox};
use fundacad_geom::jobs::GeomJobs;

/// Nothing can end a kernel call that overstays, so after this the job is answered without it.
const CANCEL_GRACE: Duration = Duration::from_secs(10);

pub fn engine(out: Arc<dyn Outbox>) -> Engine {
    static FIRST: Once = Once::new();
    FIRST.call_once(|| fundacad_engine::set_build(env!("FUNDACAD_BUILD")));
    fundacad_geom::plugins::load();
    let options = EngineOptions { cancel_grace: Some(CANCEL_GRACE), ..EngineOptions::from_env() };
    Engine::start_with(GeomJobs, Some(Arc::new(GeomJobs::default)), options, out)
}
