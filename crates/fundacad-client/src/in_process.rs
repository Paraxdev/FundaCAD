//! An engine in the app's own process, for iOS, which lets an app start no other. What it cannot do that a process can:
//! a kernel crash takes the app along, and a job the kernel never leaves keeps its thread and memory.

use crate::worker::FromWorker;
use crate::Input;
use fundacad_engine::{Client, Engine, Outbox};
use fundacad_protocol::Message;
use std::ffi::OsString;
use std::io;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// Makes an engine that answers to the outbox.
pub type StartEngine = fn(Arc<dyn Outbox>) -> Engine;

struct Frames {
    generation: u64,
    to: Mutex<Sender<Input>>,
}

impl Outbox for Frames {
    fn send(&self, msgs: &mut dyn Iterator<Item = Message>) -> io::Result<()> {
        let to = self.to.lock().unwrap_or_else(|p| p.into_inner());
        for m in msgs {
            let n = m.payload().len() + 5;
            to.send(Input::Worker(FromWorker::Frame(self.generation, m, n))).map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        Ok(())
    }
}

pub(crate) struct InProcess {
    /// Dropping it cancels what runs for it.
    engine: Option<Client>,
    generation: u64,
    to: Sender<Input>,
}

impl InProcess {
    pub fn start(start: StartEngine, env: &[(OsString, OsString)], generation: u64, to: Sender<Input>) -> Self {
        for (name, value) in env {
            if std::env::var_os(name).as_ref() != Some(value) {
                std::env::set_var(name, value);
            }
        }
        let frames = Arc::new(Frames { generation, to: Mutex::new(to.clone()) });
        let engine = Arc::new(start(frames.clone()));
        Self { engine: Some(engine.client(frames)), generation, to }
    }

    pub fn send(&mut self, text: String) -> io::Result<()> {
        self.engine.as_ref().ok_or(io::ErrorKind::BrokenPipe)?.handle(Message::Text(text));
        Ok(())
    }

    pub fn kill(&mut self) {
        if self.engine.take().is_some() {
            let _ = self.to.send(Input::Worker(FromWorker::Ended(self.generation, "it was stopped".into())));
        }
    }
}

#[cfg(test)]
#[path = "in_process_tests.rs"]
mod tests;
