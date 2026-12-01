//! The frame loop of a device plugin: a frame apart while the device moves the view, else asleep until its reader
//! wakes it or a slow tick looks at the plugin's switch.

use std::future::Future;
use std::pin::pin;
use std::task::Poll;
use std::time::{Duration, Instant};

pub const FRAME: Duration = Duration::from_millis(16);
pub const IDLE: Duration = Duration::from_millis(250);

pub type Wake = async_channel::Sender<()>;

pub fn wake_pair() -> (Wake, async_channel::Receiver<()>) {
    async_channel::bounded(1)
}

/// Tells the loop input came, dropped when a wake is already waiting.
pub fn wake(w: &Wake) {
    let _ = w.try_send(());
}

/// Runs `tick` each frame while it answers `Some(true)`, idling between quiet ticks, until it answers None. `last`
/// is the time of the previous tick, set back a frame after a sleep so the first moving frame is one frame long.
pub fn run(
    cx: &mut gpui::App,
    wake: async_channel::Receiver<()>,
    mut tick: impl FnMut(&mut Instant, &mut gpui::App) -> Option<bool> + 'static,
) {
    cx.spawn(async move |cx| {
        let mut last = Instant::now();
        let mut busy = true;
        loop {
            if busy {
                cx.background_executor().timer(FRAME).await;
            } else if wake.is_closed() {
                cx.background_executor().timer(IDLE).await;
                last = Instant::now() - FRAME;
            } else {
                either(wake.recv(), cx.background_executor().timer(IDLE)).await;
                last = Instant::now() - FRAME;
            }
            match cx.update(|cx| tick(&mut last, cx)) {
                Some(b) => busy = b,
                None => break,
            }
        }
    })
    .detach();
}

async fn either<A: Future, B: Future>(a: A, b: B) {
    let (mut a, mut b) = (pin!(a), pin!(b));
    std::future::poll_fn(|cx| {
        if a.as_mut().poll(cx).is_ready() || b.as_mut().poll(cx).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await
}
