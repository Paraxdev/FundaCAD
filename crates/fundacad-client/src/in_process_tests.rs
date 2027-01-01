use std::sync::Arc;
use std::time::{Duration, Instant};

use fundacad_engine::{error_result, Engine, EngineOptions, JobContext, Jobs, Outbox};
use fundacad_protocol::JobResult;
use serde_json::{Map, Value};

use crate::{Client, Event, Options, WorkerCommand};

#[derive(Default)]
struct NoJobs;

impl Jobs for NoJobs {
    fn rebuild(&mut self, _: &Value, _: f64, _: &Map<String, Value>, _: bool, _: &JobContext) -> JobResult {
        error_result("no rebuilds here")
    }
}

fn engine(out: Arc<dyn Outbox>) -> Engine {
    Engine::start_with(NoJobs, Some(Arc::new(NoJobs::default)), EngineOptions::from_env(), out)
}

#[test]
fn an_engine_in_this_process_answers_and_comes_back_after_it_was_stopped() {
    let (client, events) = Client::spawn(WorkerCommand::in_process(engine), Options::default()).unwrap();
    let ask = || client.request("somethingElse", Map::new()).unwrap_err().message;
    assert!(ask().contains("unknown op"), "{}", ask());
    client.kill_worker();
    let restarted = events.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(matches!(restarted, Event::WorkerRestarted { .. }));
    let late = Instant::now() + Duration::from_secs(20);
    while !ask().contains("unknown op") {
        assert!(Instant::now() < late, "{}", ask());
        std::thread::sleep(Duration::from_millis(50));
    }
}
