//! The caustic photon pass's buffers and switches. caustics.rs holds the arithmetic, photon.wgsl the kernel.

use crate::caustics::{self, BUCKETS, GRID_BYTES, MAP_AT, MAP_BYTES, MAX_PAIRS, MAX_TARGETS, UNIFORM_VEC4S};
use crate::lamps::LAMP_VEC4S;

use super::{storage, Estimator, Path, Tracer};

pub(super) struct Caustics {
    /// A stand in until the scene has solid glass, then the hash grid.
    pub(super) grid: wgpu::Buffer,
    /// Bounding spheres of the solid glass bodies that cast shadows.
    pub(super) spheres: Vec<[f32; 4]>,
    /// Any body casting shadows lets light through, so light samples look past what they meet.
    pub(super) glass: bool,
    pub(super) on: bool,
    pub(super) photons: u32,
    /// A Picture's target is swapped in for the view's.
    pub(super) aside: bool,
    /// Whose photons the grid holds, `aside` and the sample.
    pub(super) held: Option<(bool, u32)>,
}

impl Caustics {
    pub(super) fn new(device: &wgpu::Device, path: Path, cpu: bool) -> Caustics {
        let photons = match (path, cpu) {
            (_, true) => 1 << 14,
            (Path::RayQuery, _) => 1 << 17,
            (Path::Software, _) => 1 << 16,
        };
        Caustics {
            grid: storage(device, 16, wgpu::BufferUsages::empty()),
            spheres: vec![],
            glass: false,
            on: true,
            photons,
            aside: false,
            held: None,
        }
    }
}

/// What one dispatch's pass runs with, the uniform's tail.
pub(super) struct Pass {
    pub(super) live: bool,
    pub(super) photons: u32,
    pub(super) words: Vec<f32>,
}

impl Tracer {
    /// Caustics through solid glass from photons, on by default. Off, light samples pass the glass instead.
    #[doc(hidden)]
    pub fn set_caustics(&mut self, on: bool) {
        if on != self.caustics.on {
            self.caustics.on = on;
            self.reset_untimed();
        }
    }

    pub(super) fn set_glass(&mut self, spheres: Vec<[f32; 4]>, glass: bool) {
        self.caustics.glass = glass;
        if !spheres.is_empty() && self.caustics.grid.size() < GRID_BYTES {
            self.caustics.grid = storage(&self.device, GRID_BYTES, wgpu::BufferUsages::empty());
            self.bind = None;
        }
        self.caustics.spheres = spheres;
    }

    /// The pass for a dispatch of `block` sized blocks. Moving views, coarse blocks and the BSDF only estimator keep
    /// it off, so a realtime frame pays nothing for it.
    pub(super) fn photon_pass(&self, block: u32, discs: &[[f32; 3]], lamps: &[[f32; 4]]) -> Pass {
        let c = &self.caustics;
        let mut words = vec![0.0f32; UNIFORM_VEC4S * 4];
        let glass = c.glass as u32 as f32;
        words[2] = glass;
        let wanted = c.on && block == 1 && !self.moving && self.estimator != Estimator::Bsdf;
        if !wanted || c.spheres.is_empty() {
            return Pass { live: false, photons: 0, words };
        }
        let targets = caustics::fit_targets(&c.spheres, discs.len() + lamps.len() / LAMP_VEC4S);
        let (pairs, total) = caustics::pairs(discs, lamps, &targets);
        if pairs.is_empty() || total <= 0.0 || !total.is_finite() {
            return Pass { live: false, photons: 0, words };
        }
        let r = caustics::radius(caustics::first_radius(&targets, c.photons), self.sample);
        let n = c.photons;
        words[..8].copy_from_slice(&[
            r,
            total / n as f32,
            glass,
            0.0,
            f32::from_bits(targets.len() as u32),
            f32::from_bits(pairs.len() as u32),
            f32::from_bits(n),
            0.0,
        ]);
        for (k, t) in targets.iter().take(MAX_TARGETS).enumerate() {
            words[8 + k * 4..12 + k * 4].copy_from_slice(t);
        }
        let at = 8 + MAX_TARGETS * 4;
        for (k, p) in pairs.iter().take(MAX_PAIRS).enumerate() {
            words[at + k * 4..at + 4 + k * 4].copy_from_slice(p);
        }
        Pass { live: true, photons: n, words }
    }

    pub(super) fn trace_photons(&self, enc: &mut wgpu::CommandEncoder, bind: &wgpu::BindGroup, photons: u32) {
        enc.clear_buffer(&self.caustics.grid, 0, Some(BUCKETS as u64 * 4));
        enc.clear_buffer(&self.caustics.grid, MAP_AT, Some(MAP_BYTES));
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: None });
        pass.set_pipeline(&self.pipes.photons);
        pass.set_bind_group(0, bind, &[]);
        pass.dispatch_workgroups(photons.div_ceil(64), 1, 1);
    }
}
