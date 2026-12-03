# Realtime path traced viewport: numbers and plan

Measured on an RTX 4060 Ti (driver default clocks), Windows 11, release builds. The tracer picks the 4060 Ti on
Vulkan with hardware ray queries (`RayQuery` path); the integrated AMD Radeon ranks below it.

## How to measure

| What         | How                                                                                                                                                                                                                                                                                                            |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tracer alone | `cargo run --release --example bench` in `crates/fundacad-tracer`, see its header (`BENCH_LOOP=frame`, `BENCH_ORBIT=<frames>`, `BENCH_PATH=sw`)                                                                                                                                                                |
| In the app   | `FUNDACAD_TRACE_PROF=1` prints `trace-prof` (GPU ms per trace and resolve pass from timestamp queries, CPU waits, readbacks, BVH builds, restarts), `trace-worker` (ms per advance, frames/s, UI upload ms, time to first frame and to the settled picture) and `trace-host` (what restarted the accumulation) |

The shot harness drives the window at about 4 frames a second while it is behind other windows, so orbit fps is taken
from the bench, which turns the camera before every `advance` like the worker does.

## Numbers

Scenes: `small` 25k triangles, `many` 64 bodies and 1M triangles (bench); `box` and the `capsule-holder` template
(app, traced at 0.75 of the view: 960x513 for a 1280x720 window, 1440x783 for 1920x1080).

### Still camera, hardware ray query

| Scene         | Size      | spp/s before | spp/s after | to 256 spp before | after         |
| ------------- | --------- | ------------ | ----------- | ----------------- | ------------- |
| small         | 1280x720  | 1157         | 1293        | 0.22 s            | 0.20 s        |
| small         | 1920x1080 | 561          | 565         | 0.46 s            | 0.45 s        |
| many          | 1280x720  | 861          | 850         | 0.30 s            | 0.30 s        |
| many          | 1920x1080 | 375          | 376         | 0.68 s            | 0.68 s        |
| box (app)     | 960x513   |              |             | 135 ms            | 138 ms        |
| box (app)     | 1440x783  |              |             | 230 ms            | 242 to 257 ms |
| capsule (app) | 960x513   |              |             | 137 ms            | 154 to 167 ms |
| capsule (app) | 1440x783  |              |             | 231 ms            | 229 to 262 ms |

In the app the settled time did not move: a model this small needs 26 to 80 ms of GPU for 256 samples, the rest is
the slice gap, the readback and the denoise. The first frame after a view change came in 13 to 15 ms before and 5 to
6 ms after.

### Where a still frame goes (app, before)

| Cost                                       | 960x513         | 1440x783        |
| ------------------------------------------ | --------------- | --------------- |
| GPU per sample, box                        | 0.104 ms        | 0.228 ms        |
| GPU per sample, capsule                    | 0.151 ms        | 0.315 ms        |
| CPU wait per sample (one submit, one wait) | 0.15 to 0.20 ms | 0.28 to 0.37 ms |
| GPU busy while tracing                     | 28 to 35%       | 40 to 41%       |
| Resolve pass (GPU)                         | 0.009 ms        | 0.017 ms        |
| Readback (copy, map, wait, to_vec)         | 0.35 ms         | 0.76 ms         |
| UI thread texture upload                   | 0.20 ms         | 0.42 ms         |
| BVH build on load (box)                    | 0.44 ms, once   |                 |
| BVH builds during an orbit                 | none            | none            |
| Restarts not caused by a real change       | none seen       | none seen       |

### Orbit, a camera change before every frame (bench)

| Scene | Size      | Path         | Slice                | ms/frame p50 | p95   | spp/frame |
| ----- | --------- | ------------ | -------------------- | ------------ | ----- | --------- |
| small | 1280x720  | ray query    | 12 ms (before)       | 13.6         | 14.1  | 20.5      |
| small | 1280x720  | ray query    | 4 ms (after, moving) | 5.4          | 5.8   | 7.1       |
| small | 1920x1080 | ray query    | 12 ms                | 15.2         | 16.2  | 10.2      |
| small | 1920x1080 | ray query    | 4 ms                 | 7.6          | 8.0   | 4.0       |
| many  | 1280x720  | ray query    | 12 ms                | 13.6         | 14.3  | 13.0      |
| many  | 1280x720  | ray query    | 4 ms                 | 5.9          | 6.2   | 4.9       |
| many  | 1920x1080 | ray query    | 12 ms                | 16.3         | 17.1  | 6.5       |
| many  | 1920x1080 | ray query    | 4 ms                 | 8.6          | 9.0   | 2.6       |
| small | 1280x720  | software BVH | 12 ms                | 16.2         | 16.9  | 3.9       |
| small | 1920x1080 | software BVH | 12 ms                | 18.8         | 19.9  | 2.0       |
| many  | 1280x720  | software BVH | 12 ms                | 25.4         | 38.0  | 1.0       |
| many  | 1920x1080 | software BVH | 12 ms                | 72.0         | 118.6 | 1.1       |

The worker adds a 4 ms gap between slices, so the traced picture follows an orbit at about 1000 / (frame + 4) fps:
55 to 60 before, 100 to 125 after on the ray query path.

### Software BVH against ray query, still

| Scene | Size      | Software spp/s | Ray query spp/s | Ratio |
| ----- | --------- | -------------- | --------------- | ----- |
| small | 1280x720  | 190            | 1293            | 6.8x  |
| small | 1920x1080 | 93             | 565             | 6.1x  |
| many  | 1280x720  | 38             | 850             | 22x   |
| many  | 1920x1080 | 18             | 376             | 21x   |

## What changed

1. Whole samples are batched: when one sample is far under the 10 ms band target, up to 16 are submitted before one
   wait, bounded by the slice left and the cap. Same samples, same seeds, same picture.
2. While the view changes (a restart in the last 100 ms) the worker traces 4 ms slices, not 12 ms, so each orbit frame
   reaches the screen about 8 ms sooner. A still view keeps the 12 ms slices.
3. `FUNDACAD_TRACE_PROF` and `BENCH_ORBIT` for the numbers above.

## Where the time goes now

1. Small models: the GPU is idle most of a slice. A box sample costs 0.1 ms, so the fixed costs win: the 4 ms gap
   between slices, the readback and the cross device copy (the tracer has its own wgpu device, so every frame goes
   GPU, CPU, GPU).
2. Larger views: readback and upload grow with the pixels, 1.2 ms a frame at 1440x783.
3. Ray query is already used, with a BLAS per mesh kept across camera moves, the TLAS rebuilt only on edits, and
   `PREFER_FAST_TRACE`. BLAS compaction is not used; it would save memory, not trace time.

Not done yet, low risk next steps:

| Step                                                                        | Gain                                                                   |
| --------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Reuse one staging buffer for the readback                                   | part of 0.4 to 0.8 ms a frame                                          |
| Share the app's wgpu device with the tracer, paint from its texture         | the readback and upload, 0.6 to 1.2 ms a frame, and a frame of latency |
| Make the slice gap follow the band length (a 0.1 ms band needs no 4 ms gap) | up to 25% more samples on fast GPUs                                    |
| A render scale while moving (0.5)                                           | 4x fewer paths per moving frame                                        |

## Plan: temporal accumulation and an SVGF style filter

The goal: a clean picture while orbiting from 1 to 4 spp a frame, and the exact accumulated picture when still.

### Guide buffers the trace kernel writes

The kernel already writes an AOV buffer (albedo, view depth, world normal, coverage) on the first sample after a
reset, for the denoiser. The moving path needs it every frame, which is a store per pixel, no extra rays.

| Buffer                                                | Format                                          | Written by                         |
| ----------------------------------------------------- | ----------------------------------------------- | ---------------------------------- |
| Noisy colour of this frame (not summed)               | rgba16f                                         | trace                              |
| Albedo of the first hit                               | rgba8                                           | trace                              |
| Normal (octahedral) and linear depth                  | rg16f + r32f                                    | trace                              |
| Mesh or body id                                       | r32u                                            | trace                              |
| Previous view projection                              | uniform                                         | host, from the last frame's camera |
| History colour, first and second moment, sample count | rgba16f + rg16f + r16f, two of each (ping pong) | reproject                          |

Motion comes from the previous view projection: the scene is static while orbiting, so reprojecting the first hit's
world position is exact and no motion vector buffer is needed. Edits restart as today.

### Passes, in order, per moving frame

| #   | Pass                                                                                                                                                                  | Reads                    | Writes                  | Budget at 1920x1080                                      |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ | ----------------------- | -------------------------------------------------------- |
| 1   | Trace 1 spp (more if the slice allows)                                                                                                                                | scene                    | colour, guides          | 2.3 ms per spp (0.315 ms at 1440x783 scaled up, capsule) |
| 2   | Reproject and blend: find the pixel last frame, reject on depth, normal or id mismatch, blend at 1/(n+1) up to n = 32                                                 | colour, guides, history  | history, moments, count | 0.3 ms                                                   |
| 3   | Variance: from moments, or a 7x7 spatial estimate where the count is under 4                                                                                          | moments, guides          | variance                | 0.2 ms                                                   |
| 4   | A-trous, 5 rounds of a 5x5 kernel, steps 1 to 16, edge stops on depth, normal and luminance against variance; the first round's output feeds the next frame's history | colour, guides, variance | filtered                | 5 x 0.25 ms                                              |
| 5   | Modulate by albedo, tone map, write the display texture                                                                                                               | filtered, albedo         | display                 | 0.1 ms                                                   |

Total about 4.5 ms a frame at 1080p with 1 spp, inside the 4 ms moving slice at 1440x783.

### Steps

1. Write the guide buffers on every sample in the moving path (they already exist for the first sample).
2. Add the reproject pass with the previous view projection; check it with a still camera, where it must equal plain
   accumulation.
3. Add variance and the a-trous passes behind a moving flag; when the view rests, switch back to plain accumulation,
   which stays the reference picture.
4. Paint from the tracer's texture on the app's device, so the filter output skips the readback.
5. Tune the edge stops on CAD scenes: flat faces, sharp edges, thin chamfers.

## Options, short

| Option                    | Note                                                                                                                                                                                                                                                                                                                                                      |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Own temporal upscale      | Trace at 0.5 and reconstruct with the same guides and history. FSR and XeSS are upscalers, not denoisers: they need a clean input, so they only fit after the filter.                                                                                                                                                                                     |
| Hybrid primary visibility | Take the first hit from the viewport's raster gbuffer and trace only the bounces, with a half resolution trace and a depth and normal aware upscale, as the MIT licensed RT-Game-Engine (LatentWraith) does for shadows and reflections. Saves the camera ray (a minor share with ray query) but needs a shared device and the same tessellation in both. |
| Intel Open Image Denoise  | Already loaded at runtime for the settled still. Keep it for stills and export, it is too slow for moving frames.                                                                                                                                                                                                                                         |
| BLAS compaction           | Memory only; worth it for very large assemblies.                                                                                                                                                                                                                                                                                                          |

## Realtime reflections

The Realtime view lights a body's diffuse share with nine spherical harmonics of the room, and reflects the room from an
equirect map baked on the CPU from the same `rooms::radiance` the tracer and the harmonics use, so the three never drift
apart (viewport/studio_env.rs). The map is 256 by 128 with six mips, mip i prefiltered with GGX for roughness i / 5, as
three's PMREM does for FundaCAD 1; each mip blurs the one above by the lobe width it lacks. studio.wgsl samples it at
`rough * 5` and weights it with three's DFGApprox, with f0 from the body's IOR, so a smooth glass or metal shows the
softboxes' edges and a rough one a soft glow. The map is written into the studio bind group (group 2, bindings 5 and 6)
when the room changes, never rebuilt. A room bakes on its own thread the first time it is shown (about 40 ms in a debug
build), until it lands studio.wgsl reflects the SH room and the viewport draws again each frame, as FundaCAD 1's
reflections land a beat later.
