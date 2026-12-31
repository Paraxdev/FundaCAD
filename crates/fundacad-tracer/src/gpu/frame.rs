use std::time::{Duration, Instant};

use crate::bloom::{self, Bloom, Chain};

use super::photons;
use super::prof::{Cpu, Pass};
use super::{bytes, Estimator, FrameKey, GroundMode, Held, Tracer, CPU_WAIT_LIMIT, MAX_LIGHTS, WAIT_LIMIT};

/// What one dispatch aims for, short enough that the compositor and
/// the WebGPU viewport keep their frames, long enough to amortise a submit.
pub const BAND_TARGET: Duration = Duration::from_millis(10);
/// A dispatch as long as this holds up the whole screen, and a driver resets the device after a few seconds of one.
const BAND_LONGEST: Duration = Duration::from_millis(500);

/// What a bounded poll means for the frame: a timeout names the limit, so the
/// greyed Path traced says why.
pub(super) fn settle(polled: Result<wgpu::PollStatus, wgpu::PollError>, limit: Duration) -> Result<(), String> {
    match polled {
        Ok(_) => Ok(()),
        Err(wgpu::PollError::Timeout) => {
            Err(format!("the GPU did not finish a frame within {} s, it is busy or stuck", limit.as_secs_f32()))
        }
        Err(e) => Err(format!("the GPU stopped answering ({e})")),
    }
}

/// Scaled towards `target`, at most doubling per step so one fast band over the sky cannot jump to a full frame over
/// the model, in multiples of 8 rows. Never under `floor_paths`, on a shared GPU a band mostly waits its turn, unless
/// a band that small would go on past BAND_LONGEST.
pub fn adapt_rows(rows: u32, width: u32, height: u32, took: Duration, target: Duration, floor_paths: u32) -> u32 {
    let ratio = (target.as_secs_f64() / took.as_secs_f64().max(1e-6)).clamp(0.25, 2.0);
    let want = (rows as f64 * ratio).round() as u32;
    let top = height.next_multiple_of(8).max(8);
    let rows_of = |paths: u32| (paths / width.max(1)).clamp(8, top);
    let floor = rows_of(floor_paths);
    let slow = took.mul_f64(floor as f64 / rows.max(1) as f64) > BAND_LONGEST;
    let floor = if slow { rows_of(CPU_MIN_BAND_PATHS).min(floor) } else { floor };
    want.clamp(floor, top).next_multiple_of(8)
}

pub const MIN_BAND_PATHS: u32 = 65_536;
/// A software adapter shares no GPU and a slow CPU takes seconds over a GPU's band, so its bands start smaller.
pub const CPU_MIN_BAND_PATHS: u32 = 4_096;

const MAX_BATCH: u32 = 16;

/// The first alpha of a coarse picture, which the page must not count as a sample on the canvas. The canvas ignores
/// alpha, and 0 means a pixel no sample reached.
const COARSE_ALPHA: u8 = 128;

const MAX_COARSE_BLOCK: u32 = 8;

/// A shorter sample comes soon enough, and a coarse picture ahead of it reads as one bright frame.
const COARSE_MIN_SAMPLE: Duration = Duration::from_millis(40);

/// The block side that makes a coarse pass about one band long, or None when the sample is under two bands or known to
/// be short.
fn coarse_block(rows: u32, height: u32, sample_cost: Option<Duration>) -> Option<u32> {
    if rows == 0 || rows * 2 > height || sample_cost.is_some_and(|c| c < COARSE_MIN_SAMPLE) {
        return None;
    }
    let side = (height as f64 / rows as f64).sqrt().ceil() as u32;
    Some(side.min(MAX_COARSE_BLOCK))
}

/// U in trace.wgsl: 8 words, 7 vec4s, 4 lights of 2 vec4s, the light count,
/// the background, the emitter table, the ground's two, the lamp counts, the bounce limits, the clamps, the lamps and
/// the caustic pass.
pub(super) const UNIFORM_SIZE: u64 = 32
    + 7 * 16
    + 8 * 16
    + 5 * 16
    + 16
    + 2 * 16
    + (crate::lamps::MAX_LAMPS * crate::lamps::LAMP_VEC4S) as u64 * 16
    + crate::caustics::UNIFORM_VEC4S as u64 * 16;

/// What is left of `budget` after `spent`, None once it has run out.
pub(super) fn time_left(budget: Duration, spent: Duration) -> Option<Duration> {
    budget.checked_sub(spent).filter(|l| !l.is_zero())
}

/// What a light is picked by, its share of the lights' luminance.
fn power(c: [f32; 3]) -> f32 {
    bloom::luma(c).max(0.0)
}

impl Tracer {
    fn write_uniform(&self, rows: u32, block: u32) -> photons::Pass {
        let c = &self.camera;
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let norm = |a: [f32; 3]| {
            let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-20);
            [a[0] / l, a[1] / l, a[2] / l]
        };
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        let fwd = norm(sub(c.target, c.eye));
        let right = norm(cross(fwd, c.up));
        let up = cross(right, fwd);
        let aspect = self.w as f32 / self.h as f32;
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (th, ortho, pull) = match c.ortho {
            Some(o) => {
                // Behind every visible body, so none is clipped and the depth
                // AOV stays small and positive for the denoiser's relative test.
                let pull = self.bounds.map_or(0.0, |[lo, hi]| {
                    let near = (0..8)
                        .map(|k| {
                            [
                                if k & 1 == 0 { lo[0] } else { hi[0] },
                                if k & 2 == 0 { lo[1] } else { hi[1] },
                                if k & 4 == 0 { lo[2] } else { hi[2] },
                            ]
                        })
                        .map(|p| dot(sub(p, c.eye), fwd))
                        .fold(f32::INFINITY, f32::min);
                    (0.01 * dot(sub(hi, lo), sub(hi, lo)).sqrt() - near).max(0.0)
                });
                (o.half_height, 1.0, pull)
            }
            None => ((c.fov.to_radians() * 0.5).tan(), 0.0, 0.0),
        };
        let (aperture, focus) = match c.lens {
            Some(l) if c.ortho.is_none() && l.aperture_radius > 0.0 && l.focus_distance > 0.0 => {
                (l.aperture_radius, l.focus_distance)
            }
            _ => (0.0, 0.0),
        };
        let l = &self.look;
        let off = |c: f32| if c > 0.0 { c } else { f32::MAX };
        let est = match self.estimator {
            Estimator::Default => 0,
            Estimator::Nee => 1,
            Estimator::Bsdf => 2,
            Estimator::Mis => 3,
        };
        // The guides cost a write per pixel and sample, so only a frame that will be denoised keeps them.
        let guides = block == 1 && self.guided();
        let flags = guides as u32 | est << 1 | block << 3;
        let bounces = if self.moving { l.bounces.min(crate::bsdf::MOVING_BOUNCES) } else { l.bounces };
        let ints = [self.w, self.h, self.sample, self.row0, rows, self.n_inst, bounces.max(1), flags];
        let mut data: Vec<f32> = ints.map(f32::from_bits).to_vec();
        let v4 = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        for v in [
            v4(c.eye, aperture),
            v4(fwd, c.ortho.map_or(focus, |o| o.back)),
            v4(right.map(|x| x * th * aspect), 0.0),
            v4(up.map(|x| x * th), if ortho > 0.0 { (c.fov.to_radians() * 0.5).tan() / th.max(1e-9) } else { 0.0 }),
            v4(l.sky_top, l.env_intensity),
            v4(l.sky_bottom, (l.env_turn / 360.0).rem_euclid(1.0)),
            [l.exposure, ortho, pull, off(l.firefly)],
        ] {
            data.extend(v);
        }
        let lights = l.light_list();
        let lights = lights.as_slice();
        let total: f32 = lights.iter().map(|x| power(x.color)).sum();
        for k in 0..MAX_LIGHTS {
            let Some(x) = lights.get(k) else {
                data.extend([0.0; 8]);
                continue;
            };
            // 1 - cos r from f64: cos of a 1 degree radius is 1 - 1.5e-4 and
            // the cone's solid angle is 2 pi times that difference.
            let r = (x.angular_radius.clamp(0.0, 90.0) as f64).to_radians();
            let one_minus_cos = (2.0 * (r / 2.0).sin().powi(2)) as f32;
            data.extend(v4(norm(x.direction), one_minus_cos));
            data.extend(v4(x.color, power(x.color) / total.max(1e-20)));
        }
        let bg = l.background.unwrap_or([0.0; 3]);
        // The chance a light sample picks the environment, by its irradiance
        // on a face against the discs' sum.
        let env = self.env.held.as_ref().map_or(0, |e| e.up.code());
        let env_power = std::f32::consts::PI * self.env.mean * l.env_intensity;
        let p_env = if env == 0 || env_power <= 0.0 { 0.0 } else { env_power / (env_power + total) };
        let behind = (env != 0 && l.environment_behind) as u32;
        data.extend([lights.len() as u32, env, p_env.to_bits(), behind].map(f32::from_bits));
        data.extend(v4(bg, l.background.is_some() as u32 as f32));
        // Emitter power is flux and the discs' and the map's is irradiance,
        // so with both an even split; a poor one costs noise, not bias.
        let em = &self.emitters;
        let lamps = l.lamps.as_slice();
        let others = !lights.is_empty() || p_env > 0.0 || !lamps.is_empty();
        let p_em: f32 = if em.count == 0 {
            0.0
        } else if others {
            0.5
        } else {
            1.0
        };
        let em_base = self.env.tables.len() as u32;
        data.extend([em_base, em.count, p_em.to_bits(), em.total.to_bits()].map(f32::from_bits));
        let g = l.ground.filter(|g| g.mode == GroundMode::Shadow && g.extent > 0.0);
        // The luminance irradiance on the plane, which its shadow is a share of.
        let env_up = if env == 0 { 0.0 } else { (self.env.up * l.env_intensity).max(0.0) };
        // With no map the gradient lights the scene; its irradiance on a face
        // up is pi (5 top + bottom) / 6.
        let sky_mix = [0, 1, 2].map(|i| (5.0 * l.sky_top[i] + l.sky_bottom[i]) / 6.0);
        let sky_up = if env == 0 { (std::f32::consts::PI * power(sky_mix) * l.env_intensity).max(0.0) } else { 0.0 };
        let up_light: f32 =
            lights.iter().map(|x| power(x.color) * norm(x.direction)[2].max(0.0)).sum::<f32>() + env_up + sky_up;
        let ground_on = g.is_some() && (up_light > 0.0 || !lamps.is_empty());
        let g = g.unwrap_or_default();
        let run = l.seed.min(super::MAX_SEED) * 2 + l.random_pattern as u32;
        data.extend([g.centre[0], g.centre[1], g.z, g.extent * 0.5]);
        data.extend([ground_on as u32 as f32, env_up, sky_up, run as f32]);
        // The lamps take half the light samples left after the emitters when the discs or the map share them.
        let p_lamps: f32 = if lamps.is_empty() {
            0.0
        } else if lights.is_empty() && p_env <= 0.0 {
            1.0
        } else {
            0.5
        };
        let (walk_steps, diag) = crate::bsdf::walk_limits(self.moving, self.bounds);
        data.extend([lamps.len() as u32, p_lamps.to_bits(), walk_steps, diag.to_bits()].map(f32::from_bits));
        data.extend(
            [l.diffuse_bounces, l.glossy_bounces, l.transmission_bounces, l.roulette_start.max(1)].map(f32::from_bits),
        );
        let (target, from, full) = self.adaptive_target(guides);
        data.extend([off(l.firefly_direct), target, from, full]);
        let centre = self.bounds.map_or([0.0; 3], |[lo, hi]| [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5));
        let packed = crate::lamps::pack(lamps, centre);
        for v in &packed {
            data.extend(v);
        }
        let discs: Vec<[f32; 3]> = lights.iter().take(MAX_LIGHTS).map(|x| x.color).collect();
        let pass = self.photon_pass(block, &discs, &packed[..lamps.len() * crate::lamps::LAMP_VEC4S]);
        data.extend(&pass.words);
        debug_assert_eq!(data.len() * 4, UNIFORM_SIZE as usize);
        self.queue.write_buffer(&self.uniform, 0, bytes(&data));
        pass
    }

    fn dispatch(&mut self, rows: u32, block: u32) {
        let photons = self.write_uniform(rows, block);
        let bind = self.bind_group();
        let mut enc = self.device.create_command_encoder(&Default::default());
        // A picture and the view take turns within a sample and share the grid.
        let whose = Some((self.caustics.aside, self.sample));
        if photons.live && (self.row0 == 0 || self.caustics.held != whose) {
            self.caustics.held = whose;
            self.trace_photons(&mut enc, &bind, photons.photons);
        }
        {
            let timestamp_writes = self.prof.as_mut().and_then(|p| p.writes(Pass::Trace));
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
            pass.set_pipeline(self.pipes.trace());
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(self.w.div_ceil(block).div_ceil(8), rows.div_ceil(8), 1);
        }
        self.queue.submit([enc.finish()]);
        if let Some(p) = self.prof.as_mut() {
            p.traced(
                self.w.div_ceil(block) as u64 * rows.div_ceil(block) as u64,
                block == 1 && self.row0 + rows >= self.h,
            );
        }
    }

    /// Hands the profile its timestamps and prints it when due.
    pub(super) fn profile(&mut self) {
        if let Some(p) = self.prof.as_mut() {
            p.collect(&self.device, &self.queue, (self.w, self.h), self.sample >= self.cap);
        }
    }

    /// One dispatch over a band of rows. False once the sample cap is reached.
    pub fn step(&mut self) -> bool {
        self.step_rows() != 0
    }

    fn step_rows(&mut self) -> u32 {
        if self.sample >= self.cap {
            return 0;
        }
        // Bands start on a multiple of 8 rows, so a trace workgroup is one adaptive tile.
        let left = self.h - self.row0;
        let rows = if self.rows < left { (self.rows / super::TILE * super::TILE).max(super::TILE) } else { left };
        self.dispatch(rows, 1);
        self.row0 += rows;
        if self.row0 >= self.h {
            self.row0 = 0;
            self.sample += 1;
        }
        rows
    }

    /// Dispatches until `budget` has passed or the cap is reached; answers the
    /// samples completed.
    pub fn trace_for(&mut self, budget: Duration) -> u32 {
        let start = Instant::now();
        let before = self.sample;
        // One read of the clock per check: a second read can land past the budget and the subtraction panics.
        while let Some(left) = time_left(budget, start.elapsed()) {
            if self.fault().is_some() || !self.trace_band(left) {
                break;
            }
        }
        self.profile();
        self.sample - before
    }

    fn trace_band(&mut self, left: Duration) -> bool {
        let t = Instant::now();
        let batch = self.batch(left);
        let timed_rows = self.step_rows();
        if timed_rows == 0 {
            return false;
        }
        for _ in 1..batch {
            self.step();
        }
        if self.wait().is_err() {
            return false;
        }
        let took = t.elapsed() / batch;
        self.time_band(took);
        self.rows = adapt_rows(timed_rows, self.w, self.h, took, BAND_TARGET, self.min_band_paths());
        true
    }

    /// Whole samples to submit before one wait, so a fast GPU is not left idle while the CPU turns each one around.
    fn batch(&self, left: Duration) -> u32 {
        match self.sample_cost {
            Some(cost) if self.row0 == 0 && self.rows >= self.h => {
                let fits = (BAND_TARGET.min(left).as_secs_f64() / cost.as_secs_f64().max(1e-6)) as u32;
                fits.clamp(1, MAX_BATCH).min(self.cap.saturating_sub(self.sample).max(1))
            }
            _ => 1,
        }
    }

    /// Called after the band's rows are counted, so row0 0 means the sample just ended.
    fn time_band(&mut self, took: Duration) {
        self.spent += took;
        if self.row0 == 0 {
            self.sample_cost = Some(std::mem::take(&mut self.spent));
        }
    }

    /// The first sample since a reset has begun and not ended, so some rows hold no light yet.
    pub fn sample_under_way(&self) -> bool {
        self.sample == 0 && self.row0 > 0
    }

    /// A coarse picture of this restart has left, so the sample behind it may be dropped for a newer camera.
    pub fn coarse_out(&self) -> bool {
        self.coarse_out
    }

    /// `advance` until it has a frame of a whole sample. A budget of zero still traces a first sample.
    pub fn frame(&mut self, w: u32, h: u32, budget: Duration) -> Vec<u8> {
        let mut slice = budget;
        loop {
            match self.advance(w, h, slice) {
                Some(px) if self.sample > 0 || self.fault().is_some() => return px,
                _ => slice = slice.max(Duration::from_millis(1)),
            }
        }
    }

    /// One dispatch of one path per block, so a restart whose sample takes long still has a picture at once.
    fn coarse_picture(&mut self) -> Option<Vec<u8>> {
        if self.coarse_out || self.sample != 0 || self.row0 != 0 {
            return None;
        }
        let block = coarse_block(self.rows, self.h, self.sample_cost)?;
        let start = Instant::now();
        self.dispatch(self.h.div_ceil(block), block);
        if self.wait().is_err() {
            return None;
        }
        let took = start.elapsed();
        let mut pixels = self.resolve();
        pixels[3] = COARSE_ALPHA;
        self.clear_accum();
        self.coarse_out = true;
        // The rows of the full size with this many paths, so the bands keep following the adapter while none runs.
        self.rows = adapt_rows(self.h / (block * block), self.w, self.h, took, BAND_TARGET, self.min_band_paths());
        Some(pixels)
    }

    /// Applies pending scene changes, traces for `budget` and resolves. None while the first sample since a reset is
    /// unfinished, since unsampled rows are black and a frame of them flashes. When that sample takes long, a
    /// coarse picture goes first. After a fault the frame is all zeros, so a caller's loop always ends. At the cap it
    /// hands out the held frame, then the denoised one; a software band can end mid sample, so the sample count is no
    /// sign of a finished picture.
    pub fn advance(&mut self, w: u32, h: u32, budget: Duration) -> Option<Vec<u8>> {
        if self.fault().is_some() {
            return Some(vec![0; w.max(1) as usize * h.max(1) as usize * 4]);
        }
        self.resize(w, h);
        self.apply();
        if self.done() && self.held.as_ref().is_some_and(|h| h.key == self.key()) {
            self.collect_denoise();
            self.rebloom_held();
            return self.held.as_ref().map(|h| h.pixels.clone());
        }
        if let Some(px) = self.coarse_picture() {
            return Some(px);
        }
        self.trace_for(budget);
        if self.sample == 0 && self.fault().is_none() {
            return None;
        }
        // At the cap the early denoise stays up until the last one is in, so the picture does not turn noisy again.
        let pixels = self.early_frame().unwrap_or_else(|| self.resolve());
        self.held =
            Some(Held { key: self.key(), pixels: pixels.clone(), denoised: false, bloom: self.bloom, denoise: None });
        if self.done() {
            self.start_denoise();
        }
        Some(pixels)
    }

    pub(super) fn key(&self) -> FrameKey {
        (self.generation(), self.sample, (self.w, self.h))
    }
    /// Rows per dispatch.
    pub fn band(&self) -> u32 {
        self.rows
    }

    /// One workgroup of each kernel, waited on for up to `limit`. WARP compiles a kernel at its first dispatch, for
    /// a minute or more on one core, and a frame's wait would give up on it. The size and scene stay, the samples and
    /// the accumulation start over.
    pub fn warm_up(&mut self, limit: Duration) -> Result<Duration, String> {
        let started = Instant::now();
        let (w, h) = (self.w, self.h);
        self.resize(8, 8);
        let photons = self.write_uniform(8, 1);
        let bind = self.bind_group();
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(self.pipes.trace());
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(1, 1, 1);
            // No glass, so every photon returns at once.
            if !photons.live {
                pass.set_pipeline(&self.pipes.photons);
                pass.dispatch_workgroups(1, 1, 1);
            }
        }
        self.queue.submit([enc.finish()]);
        let polled = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(limit) });
        let r = settle(polled, limit).inspect_err(|e| {
            let mut f = self.fault.lock().unwrap_or_else(|p| p.into_inner());
            f.lost.get_or_insert_with(|| e.clone());
        });
        if r.is_ok() {
            self.resolve();
        }
        self.resize(w, h);
        self.reset_untimed();
        r?;
        self.warm = true;
        self.fault().map_or(Ok(started.elapsed()), Err)
    }

    /// Stops early on a fault, which `fault()` then names.
    pub fn render_samples(&mut self, n: u32) {
        while self.sample < n.min(self.cap) && self.fault().is_none() && self.step() {
            if self.wait().is_err() {
                break;
            }
        }
    }

    pub(super) fn min_band_paths(&self) -> u32 {
        if self.cpu {
            CPU_MIN_BAND_PATHS
        } else {
            MIN_BAND_PATHS
        }
    }

    fn wait_limit(&self) -> Duration {
        if self.cpu {
            CPU_WAIT_LIMIT
        } else {
            WAIT_LIMIT
        }
    }

    /// Waits for the submitted work, at most WAIT_LIMIT. A timeout or a lost
    /// device becomes the tracer's fault, so the frames after it are black.
    pub fn wait(&self) -> Result<(), String> {
        let started = Instant::now();
        let polled = if self.stalled {
            Err(wgpu::PollError::Timeout)
        } else {
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(self.wait_limit()) })
        };
        if let Some(p) = &self.prof {
            p.cpu(Cpu::Wait, started.elapsed());
        }
        settle(polled, self.wait_limit()).inspect_err(|e| {
            let mut f = self.fault.lock().unwrap_or_else(|p| p.into_inner());
            f.lost.get_or_insert_with(|| e.clone());
        })
    }

    fn read(&self, src: &wgpu::Buffer, size: u64) -> Vec<u8> {
        self.read_at(src, 0, size)
    }

    fn read_at(&self, src: &wgpu::Buffer, offset: u64, size: u64) -> Vec<u8> {
        let started = Instant::now();
        let v = self.read_raw(src, offset, size);
        if let Some(p) = &self.prof {
            p.cpu(Cpu::Readback, started.elapsed());
        }
        v
    }

    fn read_raw(&self, src: &wgpu::Buffer, offset: u64, size: u64) -> Vec<u8> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, offset, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r.is_ok());
        });
        if self.wait().is_err() || !rx.try_recv().unwrap_or(false) || self.fault().is_some() {
            return vec![0; size as usize];
        }
        let Ok(v) = staging.slice(..).get_mapped_range().map(|r| r.to_vec()) else {
            return vec![0; size as usize];
        };
        staging.unmap();
        v
    }

    /// The accumulated image tone mapped to sRGB RGBA8, rows top first.
    pub fn resolve(&mut self) -> Vec<u8> {
        self.resolve_from(false)
    }

    /// The threshold kept above what camera misses draw: the background, or
    /// else the sky or the map's mean times its intensity, so a bright sky
    /// never blooms whole.
    fn bloom_threshold(&self, b: &Bloom) -> f32 {
        let l = &self.look;
        let map = self.env.held.is_some();
        let sky = match l.background {
            Some(_) if map && l.environment_behind => self.env.mean * l.env_intensity,
            Some(bg) => bloom::luma(bg),
            None if map => self.env.mean * l.env_intensity,
            None => bloom::luma(l.sky_top).max(bloom::luma(l.sky_bottom)) * l.env_intensity,
        };
        b.threshold.max(sky + 0.05)
    }

    pub(super) fn resolve_from(&mut self, denoised: bool) -> Vec<u8> {
        let Some(b) = self.bloom else { return self.resolve_plain() };
        let r = [self.w, self.h, self.look.exposure.to_bits(), 0];
        self.queue.write_buffer(&self.resolve_uniform, 0, bytes(&r));
        let threshold = self.bloom_threshold(&b);
        let src = if denoised { &self.hdr } else { &self.accum };
        let chain = self.chain.get_or_insert_with(|| Chain::new(&self.device));
        let mut enc = self.device.create_command_encoder(&Default::default());
        let (glow, size) = chain.encode(&self.device, &self.queue, &mut enc, src, (self.w, self.h), &b, threshold);
        self.queue.write_buffer(&self.glow_uniform, 0, bytes(&[size.0, size.1, 0, 0]));
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipes.glow_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.resolve_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: src.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: glow.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: self.glow_uniform.as_entire_binding() },
            ],
        });
        {
            let timestamp_writes = self.prof.as_mut().and_then(|p| p.writes(Pass::Resolve));
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
            pass.set_pipeline(&self.pipes.glow);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
        }
        self.queue.submit([enc.finish()]);
        self.read(&self.out, self.w as u64 * self.h as u64 * 4)
    }

    fn resolve_plain(&mut self) -> Vec<u8> {
        let r = [self.w, self.h, self.look.exposure.to_bits(), 0];
        self.queue.write_buffer(&self.resolve_uniform, 0, bytes(&r));
        let bind = match &self.resolve_bind {
            Some(b) => b.clone(),
            None => {
                let b = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.pipes.resolve_bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.resolve_uniform.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: self.accum.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: self.out.as_entire_binding() },
                    ],
                });
                self.resolve_bind = Some(b.clone());
                b
            }
        };
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let timestamp_writes = self.prof.as_mut().and_then(|p| p.writes(Pass::Resolve));
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes });
            pass.set_pipeline(&self.pipes.resolve);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
        }
        self.queue.submit([enc.finish()]);
        self.read(&self.out, self.w as u64 * self.h as u64 * 4)
    }

    /// The accumulation as exposed linear rgb, rows top first: what resolve.wgsl
    /// tone maps.
    pub fn read_hdr(&self) -> Vec<[f32; 3]> {
        let raw = self.read(&self.accum, self.w as u64 * self.h as u64 * 16);
        let e = self.look.exposure;
        raw.chunks_exact(16)
            .map(|c| {
                let f = |k: usize| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap());
                let n = f(3).max(1.0);
                [f(0) / n * e, f(1) / n * e, f(2) / n * e]
            })
            .collect()
    }

    /// The samples each pixel took, which adaptive sampling lets fall behind the passes.
    pub fn read_counts(&self) -> Vec<f32> {
        if !self.guided() {
            let raw = self.read(&self.accum, self.w as u64 * self.h as u64 * 16);
            return raw.chunks_exact(16).map(|c| f32::from_le_bytes(c[12..16].try_into().unwrap())).collect();
        }
        let tiles = self.read_tiles();
        let tw = super::tiles(self.w, self.h).0;
        (0..self.w * self.h)
            .map(|i| tiles[((i / self.w / super::TILE) * tw + i % self.w / super::TILE) as usize][2])
            .collect()
    }

    /// Per adaptive tile after the last whole sample, as trace.wgsl tile_slot keeps them: the mean relative noise per
    /// sample, the variance of the mean over one sample's, the samples taken.
    pub fn read_tiles(&self) -> Vec<[f32; 4]> {
        let (tw, th) = super::tiles(self.w, self.h);
        let n = tw as u64 * th as u64;
        let at = self.w as u64 * self.h as u64 * 48 + (self.sample & 1) as u64 * n * 16;
        self.read_at(&self.aov, at, n * 16)
            .chunks_exact(16)
            .map(|c| [0, 1, 2, 3].map(|k| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap())))
            .collect()
    }

    /// Three vec4 per pixel, means over the samples as trace.wgsl write_guides keeps them. What the denoiser reads.
    pub fn read_aovs(&self) -> Vec<[f32; 4]> {
        let raw = self.read(&self.aov, self.w as u64 * self.h as u64 * 48);
        raw.chunks_exact(16)
            .map(|c| [0, 1, 2, 3].map(|k| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap())))
            .collect()
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
