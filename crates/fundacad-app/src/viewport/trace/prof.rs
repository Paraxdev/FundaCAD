//! With FUNDACAD_TRACE_PROF set, the tracer thread prints once a second what a frame of the trace cost, and a line
//! when a view settles: how long from the change to its first frame and to its finished picture.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy)]
struct Sum {
    ms: f64,
    n: u32,
}

impl Sum {
    fn add(&mut self, d: Duration) {
        self.ms += d.as_secs_f64() * 1e3;
        self.n += 1;
    }
    fn avg(self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.ms / self.n as f64
        }
    }
}

static UPLOAD: Mutex<Sum> = Mutex::new(Sum { ms: 0.0, n: 0 });

pub fn on() -> bool {
    fundacad_tracer::profiling()
}

/// The UI thread's copy of a frame into its texture.
pub fn upload(d: Duration) {
    UPLOAD.lock().unwrap_or_else(|p| p.into_inner()).add(d);
}

pub struct WorkerProf {
    since: Instant,
    advance: Sum,
    published: u32,
    marks: u32,
    mark: Option<(u64, Instant, Option<Duration>)>,
}

impl WorkerProf {
    pub fn new() -> Self {
        WorkerProf { since: Instant::now(), advance: Sum::default(), published: 0, marks: 0, mark: None }
    }

    pub fn advanced(&mut self, d: Duration) {
        self.advance.add(d);
    }

    pub fn marked(&mut self, mark: u64) {
        if self.mark.is_none_or(|(m, ..)| m != mark) {
            self.marks += 1;
            self.mark = Some((mark, Instant::now(), None));
        }
    }

    pub fn published(&mut self, mark: u64, samples: u32, settled: bool, size: (u32, u32)) {
        self.published += 1;
        let Some((m, at, first)) = self.mark.as_mut().filter(|(m, ..)| *m == mark) else { return };
        let first = *first.get_or_insert_with(|| at.elapsed());
        if settled {
            let ms = |d: Duration| d.as_secs_f64() * 1e3;
            eprintln!(
                "trace-worker: mark {m} settled at {samples} spp {}x{}, first frame {:.0} ms, settled {:.0} ms",
                size.0,
                size.1,
                ms(first),
                ms(at.elapsed())
            );
            self.mark = None;
            self.report(size);
        }
    }

    pub fn tick(&mut self, size: (u32, u32)) {
        if self.since.elapsed().as_secs_f64() >= 1.0 {
            self.report(size);
        }
    }

    fn report(&mut self, size: (u32, u32)) {
        let secs = self.since.elapsed().as_secs_f64();
        let upload = std::mem::take(&mut *UPLOAD.lock().unwrap_or_else(|p| p.into_inner()));
        if self.advance.n > 0 || upload.n > 0 {
            eprintln!(
                "trace-worker: {}x{} advance {:.2} ms x{}, {:.0} frames/s, {} view changes, ui upload {:.2} ms x{}",
                size.0,
                size.1,
                self.advance.avg(),
                self.advance.n,
                self.published as f64 / secs,
                self.marks,
                upload.avg(),
                upload.n
            );
        }
        let mark = self.mark;
        *self = WorkerProf { mark, ..WorkerProf::new() };
    }
}
