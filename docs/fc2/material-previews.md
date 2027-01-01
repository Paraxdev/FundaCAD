# Material previews: rig, format and cache

The Render dock Material library shows each material on the FundaCAD object, a turned ball with flats, slots, rings and a dish, rendered by `fundacad-tracer` in one fixed studio
scene, so finishes compare across documents and sessions. The scene never follows the theme, the viewport background
or the document's environment.

| Part                   | Where                                                          |
| ---------------------- | -------------------------------------------------------------- |
| Scene and rig          | `crates/fundacad-app/src/viewport/trace/studio_ball.rs`        |
| The object             | `crates/fundacad-app/src/viewport/trace/studio_object.rs`      |
| Key and file name      | `crates/fundacad-app/src/shell/render_dock/previews/key.rs`    |
| JPEG codec             | `crates/fundacad-app/src/shell/render_dock/previews/codec.rs`  |
| Disk store and pruning | `crates/fundacad-app/src/shell/render_dock/previews/store.rs`  |
| Memory LRU             | `crates/fundacad-app/src/shell/render_dock/previews/lru.rs`    |
| Render worker and pace | `crates/fundacad-app/src/shell/render_dock/previews/worker.rs` |
| Realtime pictures      | `crates/fundacad-app/src/viewport/stage.rs`                    |
| What the ball mirrors  | `crates/fundacad-app/src/viewport/stage_surround.rs`           |
| Global and tile choice | `crates/fundacad-app/src/shell/render_dock/previews/mod.rs`    |

## The studio rig

Z up, model units are mm.

| What        | Value                                                                                                  |
| ----------- | ------------------------------------------------------------------------------------------------------ |
| Object      | about radius 10, center (0, 0, 10), stands on the floor; material is `feed::page_material` unchanged   |
| Floor       | checker of 6 mm cells, 24 cells across, sRGB `#5a5e64` and `#464a50`, roughness 0.8                    |
| Sweep       | bends up at y 30 with radius 25 into a `#464a50` back wall up to z 120                                 |
| Camera      | fov 28, target the object center, distance 56, 14 degrees above the floor, looking along +Y            |
| Background  | sRGB `#2e3237` for rays that miss                                                                      |
| Key lamp    | area 30 x 30 at (-40, -30, 55), power 0.2, color (1, 0.98, 0.95)                                      |
| Fill lamp   | area 20 x 40 at (45, -20, 20), power 0.05, color (0.85, 0.9, 1)                                       |
| Rim lamp    | area 40 x 15 at (10, 60, 50), power 0.1, white                                                         |
| Sun         | none, an empty `Lights` list                                                                           |
| Environment | Studio room at intensity 0.03, 12 bounces                                                              |
| Picture     | 160 x 160 px, 256 samples, exposure 0.65, `Quality::Standard` denoise                                  |

All lamps aim at the object's center. Its radius is 0.36 of the frame side. 160 px covers the 56 px picked preview at
2x scale and the 36 px tile at 4x. At 128 samples the filter leaves blotches on chrome, 256 is clean. No bloom, it only
smears at this size.

The object is drawn in FundaCAD, `crates/fundacad-app/assets/preview/object.funda`. After a change to it, run
`python tools/preview-object/build.py <fundacad-engine>`, which writes `object.mesh` beside it with face ids and smooth
normals, so edge wear and chipping show on it too.

## Realtime first

`stage.rs` holds a second Realtime renderer on a device of its own, made from the window's adapter. It draws the same
object, floor, camera and lamps as `studio_ball.rs`, so its picture stands in for the traced one until that lands.
Realtime reflections only see what is on the picture, so `stage_surround.rs` works out the lit floor, wall and room as
the ball's middle sees them and the stage takes that panorama as its environment:

1. Disk hits are served first, then every wanted key without a file gets a Realtime picture, then the traces run.
2. A trace starts once nothing new was wanted for 300 ms, so a slider drag is drawn in Realtime alone.
3. The Realtime picture of a material is a draft. It is kept in memory and never written to disk, as the key's file
   always holds the traced picture.
4. The Environment tab's tiles use the same stage: balls on a table in the light of a room or a panorama, with that
   environment behind them. These are final, stored like the others under `PLACE_VERSION`.
5. The stage is made as soon as a material is wanted, even when every tile comes from disk, as its pipelines take about
   two seconds. It is dropped after ten minutes without a draft. On OpenGL, on a device fault or after three pictures
   over 2 s in a row there are none: a material keeps the dot until its trace lands and a panorama's tile shows its
   flat picture.

## Load

One preview renders at a time on a second `Tracer` made lazily on the worker thread and dropped after 20 s idle. Each
4 ms slice of tracing is followed by three times its length of rest, so the preview's GPU duty stays near a quarter.
Measured on an RTX 4060 Ti: 22 starter previews in 5.1 s including device creation, GPU busy 12 to 23 percent in
200 ms samples. A warm cache serves the same 22 in 6 ms and makes no device. A device that fails to start, or a
preview over 10 s, leaves the Realtime picture for the session with no retry. Scrolling the 230 material library for 12 s gives the same frame
intervals with the worker switched off, on a cold cache and on a warm one: p50 34.7 ms, p99 35.1 ms, max 35.5 ms.

## File format

128 x 128, 256 spp, a trous filter (OIDN not installed), RTX 4060 Ti, Vulkan, ray query path. PNG is the `image`
crate at `CompressionType::Best` with adaptive filters, RGB. JPEG is the `image` crate `JpegEncoder`. PSNR is JPEG q85
against the PNG. Times are full speed GPU time per picture. Measured on the first probe rig at 128 px, before the lamps
were scaled down and the picture grew to the final values above.

| Material           | ms  | PNG   | JPEG q80 | JPEG q85 | JPEG q90 | PSNR q85 |
| ------------------ | --- | ----- | -------- | -------- | -------- | -------- |
| Matte red          | 55  | 15396 | 3357     | 3842     | 4708     | 37.3 dB  |
| Chrome             | 61  | 19040 | 3677     | 4184     | 5136     | 37.3 dB  |
| Brushed gold       | 112 | 18907 | 3673     | 4218     | 5203     | 37.2 dB  |
| Glass, clear       | 159 | 16499 | 3121     | 3526     | 4283     | 38.0 dB  |
| Diamond (IOR 2.42) | 174 | 18439 | 3376     | 3851     | 4703     | 37.5 dB  |
| Jade (subsurface)  | 141 | 14010 | 3204     | 3639     | 4447     | 37.7 dB  |
| Car paint (coat)   | 67  | 17606 | 3520     | 4016     | 4947     | 37.6 dB  |
| Emission           | 69  | 12648 | 3180     | 3718     | 4578     | 37.0 dB  |
| Mean               |     | 16568 | 3389     | 3874     | 4751     |          |

On the final rig: PNG mean 16496 bytes, JPEG q85 mean 3779 bytes (matte red 3757, chrome 3894, brushed gold 4043,
glass 3412, diamond 3828, jade 3605, car paint 3944, emission 3751). The 22 starter materials take 78599 bytes on disk.

Choice: baseline JPEG at quality 85, RGB, no alpha (the backdrop is opaque). It is about 4.3 times smaller than the best
PNG with no visible blocking or banding on chrome and glass at 4x zoom. q80 shows faint ringing round highlights at 4x
zoom, q90 costs 23 percent more for no visible gain.

Rejected:

1. Lossy WebP, about 1.9 KB, because the `image` crate has no lossy WebP encoder and a C dependency is not worth 2 KB
   a file.
2. Optimized Huffman tables, about 25 percent smaller, because the `image` JPEG encoder has no switch for them.
3. 96 px, about 2.9 KB, because the 56 px picked preview would upscale on 2x screens.

## Cache

The key is `RENDER_VERSION` plus the `{:?}` of the `PageMaterial` the tracer receives, hashed with Blake2b 128. A copy or
a rename of a material shares one file, and a new `PageMaterial` field changes every key by itself. Files are
`v{RENDER_VERSION}-{32 hex}.jpg` under `dirs::data_local_dir()/FundaCAD 2/previews`; `FUNDACAD_PREVIEW_DIR` overrides
the folder for tests and harness runs. Writes go to a temporary file and are renamed into place. A file that fails to
decode is deleted and rendered again.

The folder is pruned when it passes 8 MiB, down to 6 MiB: first files of another render version, then temporary files
older than an hour, then the oldest by modified time. A disk hit touches the file's modified time, so the order is
least recently used. In memory the last 320 decoded images are kept (100 KB each).

## When to bump RENDER_VERSION

`RENDER_VERSION` in `studio_ball.rs` must go up by one in the same commit as any change that alters preview pixels:
the rig (lamps, floor, sweep, camera, background, room, bounces), the size, the sample count, the denoise quality, the
JPEG quality, or a tracer change to shading, sampling, denoising or tone mapping. Without the bump the old files stay
on screen until pruned. A change to `PageMaterial` alone needs no bump, the key already changes. Reviewers check this
on every tracer change.
