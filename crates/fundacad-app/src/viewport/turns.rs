//! Pipelines built aside on OpenGL, one at a time and only while the drawing thread stands still. Note: wgpu holds the
//! OpenGL context for the whole compile of a pipeline and panics in any thread that waited a second for it.

use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};

/// The builder's end.
pub struct Gate {
    ready: Sender<()>,
    go: Receiver<()>,
}

/// The drawing thread's end.
pub struct Turns {
    ready: Receiver<()>,
    go: Sender<()>,
    /// The builder waits for its turn.
    stands: bool,
}

thread_local! {
    static GATE: RefCell<Option<Gate>> = const { RefCell::new(None) };
}

pub fn pair() -> (Turns, Gate) {
    let ((ready, has_ready), (go, may_go)) = (channel(), channel());
    (Turns { ready: has_ready, go, stands: false }, Gate { ready, go: may_go })
}

/// Runs `f`, which starts at its first turn and stops at every [`next`].
pub fn build<R>(gate: Option<Gate>, f: impl FnOnce() -> R) -> R {
    GATE.set(gate);
    next();
    let made = f();
    GATE.take();
    made
}

/// Hands the context back until the drawing thread gives the next turn. Does nothing where nobody takes turns.
pub fn next() {
    GATE.with_borrow(|gate| {
        let Some(gate) = gate else { return };
        if gate.ready.send(()).is_err() || gate.go.recv().is_err() {
            // Nobody wants the pipelines any more. Going on, or freeing what was made, would use the context.
            loop {
                std::thread::park();
            }
        }
    });
}

impl Turns {
    /// Lets the builder make one pipeline and waits for it. A builder that is not there yet is waited for only when
    /// `wait` says so. False once the builder is done.
    pub fn give(&mut self, wait: bool) -> bool {
        if !self.stands {
            match self.ready.try_recv() {
                Ok(()) => self.stands = true,
                Err(TryRecvError::Empty) if wait => self.stands = self.ready.recv().is_ok(),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {}
            }
        }
        self.stands = self.stands && self.go.send(()).is_ok() && self.ready.recv().is_ok();
        self.stands
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
