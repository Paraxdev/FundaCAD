# Tracer showcase

Renders procedural scenes, in millimetres, headless at a fixed size and sample count, and prints one benchmark line per scene.

```sh
cd crates/fundacad-tracer
cargo run --release --example showcase
```

| Variable | Default | Meaning |
|---|---|---|
| SHOW_OUT | target/showcase | Output folder |
| SHOW_SCENES | all | Any of product, still, mech, night, sss, chess |
| SHOW_W, SHOW_H | 1920, 1080 | Image size |
| SHOW_SPP | 2048 | Samples per pixel |
| SHOW_MAX_S | 150 | Seconds per scene, the render stops at whichever limit comes first |
| SHOW_PREVIEW | off | 1 renders a quarter size at 32 spp and prints the exposure for a mid grey mean |
| SHOW_REST_S | 15 | Pause between scenes to rest the GPU |
