//! FUNDACAD_TRACE_PROF=1 prints, about once a second to stderr, what the tracer spent: GPU time per trace and resolve
//! pass from timestamp queries where the adapter has them, and CPU time in waits, readbacks and scene builds.

use std::time::{Duration, Instant};

const PAIRS: u32 = 64;
const PERIOD: Duration = Duration::from_secs(1);

pub fn wanted() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FUNDACAD_TRACE_PROF").is_some_and(|v| v != "0"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Trace,
    Resolve,
}

#[derive(Clone, Copy)]
pub enum Cpu {
    Wait,
    Readback,
    Apply,
}

struct Gpu {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    staging: wgpu::Buffer,
    period_ns: f64,
    kinds: Vec<Pass>,
}

#[derive(Default, Clone, Copy)]
struct Sum {
    ms: f64,
    n: u32,
}

pub struct Prof {
    gpu: Option<Gpu>,
    since: Instant,
    pass: [Sum; 2],
    cpu: std::sync::Mutex<[Sum; 3]>,
    samples: u64,
    paths: u64,
    resets: u32,
}

impl Prof {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Prof {
        let gpu = device.features().contains(wgpu::Features::TIMESTAMP_QUERY).then(|| Gpu {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("trace prof"),
                ty: wgpu::QueryType::Timestamp,
                count: PAIRS * 2,
            }),
            resolved: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: PAIRS as u64 * 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            staging: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: PAIRS as u64 * 16,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            period_ns: queue.get_timestamp_period() as f64,
            kinds: Vec::new(),
        });
        if gpu.is_none() {
            eprintln!("trace-prof: no TIMESTAMP_QUERY on this adapter, CPU timings only");
        }
        Prof { gpu, ..Prof::empty() }
    }

    /// The timestamp writes for the next pass of `kind`, None when the set is full until `collect`.
    pub fn writes(&mut self, kind: Pass) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let g = self.gpu.as_mut()?;
        let at = g.kinds.len() as u32;
        if at >= PAIRS {
            return None;
        }
        g.kinds.push(kind);
        Some(wgpu::ComputePassTimestampWrites {
            query_set: &g.set,
            beginning_of_pass_write_index: Some(at * 2),
            end_of_pass_write_index: Some(at * 2 + 1),
        })
    }

    pub fn cpu(&self, kind: Cpu, took: Duration) {
        let mut cpu = self.cpu.lock().unwrap_or_else(|p| p.into_inner());
        let s = &mut cpu[kind as usize];
        s.ms += took.as_secs_f64() * 1e3;
        s.n += 1;
    }

    pub fn traced(&mut self, paths: u64, sample_done: bool) {
        self.paths += paths;
        self.samples += sample_done as u64;
    }

    pub fn reset(&mut self) {
        self.resets += 1;
    }

    /// Reads the timestamps once the set is full or the period is up, then prints when the period is up or `now`.
    pub fn collect(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: (u32, u32), now: bool) {
        let due = now || self.since.elapsed() >= PERIOD;
        if let Some(g) = self.gpu.as_mut().filter(|g| !g.kinds.is_empty() && (due || g.kinds.len() as u32 >= PAIRS)) {
            let n = g.kinds.len() as u32;
            let mut enc = device.create_command_encoder(&Default::default());
            enc.resolve_query_set(&g.set, 0..n * 2, &g.resolved, 0);
            enc.copy_buffer_to_buffer(&g.resolved, 0, &g.staging, 0, n as u64 * 16);
            queue.submit([enc.finish()]);
            g.staging.slice(..n as u64 * 16).map_async(wgpu::MapMode::Read, |_| {});
            let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) });
            if let Ok(view) = g.staging.slice(..n as u64 * 16).get_mapped_range() {
                for (k, pair) in view.chunks_exact(16).enumerate() {
                    let t = |o: usize| u64::from_le_bytes(pair[o..o + 8].try_into().unwrap());
                    let ms = t(8).saturating_sub(t(0)) as f64 * g.period_ns / 1e6;
                    let s = &mut self.pass[g.kinds[k] as usize];
                    s.ms += ms;
                    s.n += 1;
                }
            }
            g.staging.unmap();
            g.kinds.clear();
        }
        if !due {
            return;
        }
        let secs = self.since.elapsed().as_secs_f64();
        let avg = |s: Sum| if s.n == 0 { 0.0 } else { s.ms / s.n as f64 };
        let [tr, rs] = self.pass;
        let [wait, read, apply] = *self.cpu.lock().unwrap_or_else(|p| p.into_inner());
        eprintln!(
            "trace-prof: {}x{} {:.0} spp/s {:.0} Mpaths/s, gpu trace {:.3} ms x{} ({:.0}% busy), gpu resolve {:.3} ms x{}, cpu wait {:.2} ms x{}, readback {:.2} ms x{}, apply {:.2} ms x{}, resets {}",
            size.0,
            size.1,
            self.samples as f64 / secs,
            self.paths as f64 / secs / 1e6,
            avg(tr),
            tr.n,
            (tr.ms + rs.ms) / (secs * 10.0),
            avg(rs),
            rs.n,
            avg(wait),
            wait.n,
            avg(read),
            read.n,
            avg(apply),
            apply.n,
            self.resets,
        );
        *self = Prof { gpu: self.gpu.take(), ..Prof::empty() };
    }

    fn empty() -> Prof {
        Prof {
            gpu: None,
            since: Instant::now(),
            pass: [Sum::default(); 2],
            cpu: Default::default(),
            samples: 0,
            paths: 0,
            resets: 0,
        }
    }
}
