// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! Task dispatch: worker threads, one timer thread, and the `android_main` thread's queue.

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use android_activity::AndroidAppWaker;
use gpui::{
    PlatformDispatcher, Priority, RunnableVariant, profiler,
    queue::{PriorityQueueReceiver, PriorityQueueSender},
};
use parking_lot::{Condvar, Mutex};

/// A phone has few big cores; GPUI's background work is light there.
const MIN_THREADS: usize = 2;
const MAX_THREADS: usize = 4;

struct TimerEntry {
    at: Instant,
    seq: u64,
    runnable: RunnableVariant,
}

impl PartialEq for TimerEntry {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.seq) == (other.at, other.seq)
    }
}
impl Eq for TimerEntry {}
impl PartialOrd for TimerEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TimerEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.at, self.seq).cmp(&(other.at, other.seq))
    }
}

#[derive(Default)]
struct Timers {
    state: Mutex<TimerState>,
    changed: Condvar,
}

#[derive(Default)]
struct TimerState {
    heap: BinaryHeap<Reverse<TimerEntry>>,
    next_seq: u64,
    closed: bool,
}

pub(crate) struct AndroidDispatcher {
    main_sender: PriorityQueueSender<RunnableVariant>,
    waker: AndroidAppWaker,
    background_sender: PriorityQueueSender<RunnableVariant>,
    timers: Arc<Timers>,
    main_thread_id: thread::ThreadId,
    _threads: Vec<thread::JoinHandle<()>>,
}

impl AndroidDispatcher {
    /// Must be created on the `android_main` thread, which becomes the main thread. The returned
    /// receiver yields the runnables dispatched to it, the event loop runs them.
    pub(crate) fn new(waker: AndroidAppWaker) -> (Self, PriorityQueueReceiver<RunnableVariant>) {
        let (main_sender, main_receiver) = PriorityQueueReceiver::new();
        let (background_sender, background_receiver) = PriorityQueueReceiver::new();

        let thread_count =
            thread::available_parallelism().map_or(MIN_THREADS, |n| n.get()).clamp(MIN_THREADS, MAX_THREADS);
        let mut threads: Vec<_> = (0..thread_count)
            .filter_map(|index| {
                let receiver = background_receiver.clone();
                thread::Builder::new()
                    .name(format!("Worker-{index}"))
                    .spawn(move || {
                        for runnable in receiver.iter() {
                            run(runnable);
                        }
                    })
                    .map_err(|error| log::error!("failed to start a worker thread: {error}"))
                    .ok()
            })
            .collect();

        let timers = Arc::new(Timers::default());
        match thread::Builder::new().name("Timer".into()).spawn({
            let timers = timers.clone();
            move || run_timers(&timers)
        }) {
            Ok(handle) => threads.push(handle),
            Err(error) => log::error!("failed to start the timer thread: {error}"),
        }

        let dispatcher = Self {
            main_sender,
            waker,
            background_sender,
            timers,
            main_thread_id: thread::current().id(),
            _threads: threads,
        };
        (dispatcher, main_receiver)
    }
}

/// Runs one task, recording it for the profiler.
pub(crate) fn run(runnable: RunnableVariant) {
    let location = runnable.metadata().location;
    let spawned = runnable.metadata().spawned;
    profiler::update_running_task(spawned, location);
    runnable.run();
    profiler::save_task_timing();
}

/// Sleeps on the condvar until the earliest timer is due, or without a deadline while none is
/// armed, so an idle app has no wakeups.
fn run_timers(timers: &Timers) {
    let mut state = timers.state.lock();
    loop {
        if state.closed {
            return;
        }
        let now = Instant::now();
        match state.heap.peek().map(|Reverse(entry)| entry.at) {
            None => timers.changed.wait(&mut state),
            Some(at) if at > now => {
                timers.changed.wait_for(&mut state, at - now);
            }
            Some(_) => {
                if let Some(Reverse(entry)) = state.heap.pop() {
                    drop(state);
                    run(entry.runnable);
                    state = timers.state.lock();
                }
            }
        }
    }
}

impl Drop for AndroidDispatcher {
    fn drop(&mut self) {
        self.timers.state.lock().closed = true;
        self.timers.changed.notify_all();
    }
}

impl PlatformDispatcher for AndroidDispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread_id
    }

    fn dispatch(&self, runnable: RunnableVariant, priority: Priority) {
        if let Err(error) = self.background_sender.send(priority, runnable) {
            // The workers are gone, so the app is shutting down. A runnable that wraps a !Send
            // future must not be dropped on this thread.
            std::mem::forget(error);
        }
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, priority: Priority) {
        match self.main_sender.send(priority, runnable) {
            Ok(()) => self.waker.wake(),
            // The receiver is gone: the app is shutting down. The runnable may wrap a !Send
            // future, which must not be dropped on this (maybe background) thread.
            Err(error) => std::mem::forget(error),
        }
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        let mut state = self.timers.state.lock();
        if state.closed {
            // Dropping would cancel the task; leaking leaves it pending, as at shutdown.
            std::mem::forget(runnable);
            return;
        }
        let seq = state.next_seq;
        state.next_seq += 1;
        state.heap.push(Reverse(TimerEntry { at: Instant::now() + duration, seq, runnable }));
        drop(state);
        self.timers.changed.notify_one();
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        thread::spawn(f);
    }
}
