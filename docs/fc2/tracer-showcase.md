# Tracer showcase

Renders procedural scenes, in millimetres, headless at a fixed size and sample count, and prints one benchmark line per scene.

```sh
cd crates/fundacad-tracer
cargo run --release --example showcase
```

| Variable | Default | Meaning |
|---|---|---|
| SHOW_OUT | target/showcase | Output folder |
| SHOW_SCENES | all | Comma list of the scene names below |
| SHOW_W, SHOW_H | 1920, 1080 | Image size |
| SHOW_SPP | 2048 | Samples per pixel |
| SHOW_MAX_S | 150 | Seconds per scene, the render stops at whichever limit comes first |
| SHOW_PREVIEW | off | 1 renders a quarter size at 32 spp and prints the exposure for a mid grey mean |
| SHOW_REST_S | 15 | Pause between scenes to rest the GPU |
| SHOW_HIDE | none | Comma list of body id prefixes to leave out, to narrow down a fault |
| SHOW_OIDN | app install | Folder holding Open Image Denoise, for the denoise scene |
| SHOW_LAB | off | Set to run the denoise lab instead of the beauty render: each scene at a few sample counts through each denoiser against a reference, with crops of the worst edges, side by sides and a lab.md table |
| SHOW_LAB_SPP | 16,64 | Sample counts the lab denoises |
| SHOW_LAB_REF | 4096 | Samples of the lab's reference |
| SHOW_LAB_ENGINES | filter,funda,oidn | Denoisers the lab runs; a funda variant such as funda:s3:f6:n8 sets sigma, firefly and glass normal power |

The output folder gets one PNG per scene, `contact-sheet.png` with every scene, `contact-sheet-new.png` with the scenes from glass-top on, and `bench.md` with time, samples, triangles (instanced and unique) and acceleration build time. Preview files take a `preview-` prefix.

## Scenes

| Scene | What it checks |
|---|---|
| product | Studio product shot, coated and metal materials |
| still | Still life, soft light and mixed materials |
| mech | Mechanical parts, metals and fine detail |
| night | Night scene lit by lamps and emitters |
| sss | Subsurface scattering |
| chess | Chess set, many similar bodies on a board |
| glass-top | Glass seen from above on a patterned floor under a sun: clear ball, tinted block, rough can, concave bowl, plano-concave lens, amber ring, a dispersive prism and a gem, all resting flush on the floor. The floor must read through every piece, a flat sky coloured patch means the backdrop leaks through glass or a ray leaving it starts under the floor |
| flags | The glass set on a shadow catcher ground over a set background colour, with labels: a sphere that casts no shadow next to one that does, a holdout cutting a hole in a checker cutout plate, a camera invisible torus seen only in a mirror, a 0.4 alpha sphere and a slab that receives no shadow |
| lights | A closed room with 20 coloured lamps of every kind (points in glowing bulbs, spots, areas, one aimed straight down, where the tangent the scene derives from world up is zero), emissive neon, orb and strips, and a no light sign. The tracer keeps 16 lamps, so the last 4 spots on the framed panels must stay dark and the run prints how many were left out |
| materials | Labelled grid of sweeps, one row per parameter: roughness, metal roughness, metalness, glass roughness, IOR, dispersion, tint distance, coat roughness, subsurface scale, sheen and emission |
| archviz | A furnished room with a window, a sun patch on the rug, sky and an area fill lamp in the window opening that must not block the sun, about 480k triangles, sheen sofa, subsurface shade and fruit, glass table and pane, books, plant, a chrome knot and depth of field on the coffee table |
| big | 1936 instances of 6 shared meshes in mixed materials with depth of field, to time the acceleration build |
| denoise | The archviz room at 16 spp rendered raw, with the edge aware filter and with Open Image Denoise, as `denoise-raw.png`, `denoise-filter.png`, `denoise-oidn.png` and one labelled split frame `denoise.png` |
