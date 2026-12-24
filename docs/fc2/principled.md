# Principled material

FundaCAD 2's material is one Principled BSDF, its fields named after Blender's Principled BSDF sockets so the shader
node editor planned later can compile a graph to WGSL that feeds them by socket name.

## Where materials live

- Document: the `materials` library (a list of entries with an `id`) and `bodyMaterial` (body id to material id).
  `crates/fundacad-app/src/viewport/material.rs` reads an entry into `Finish`, holds the starter presets (`STARTER`)
  and writes edits (`set_field`). Paint slots override the colour only (`viewport/paint.rs`).
- Editor: the Render dock's Material tab, `shell/render_dock/materials.rs`, one slider per `Field`.
- Raster: `material::gpu` packs three rows into the body uniform (`paint`, `finish`, `optics` in `viewport/shader.wgsl`),
  lit by `viewport/studio.wgsl` in the Realtime look.
- Tracer: `viewport/trace/feed.rs` turns a `Finish` into the tracer's `PageMaterial`,
  `crates/fundacad-tracer/src/material.rs` packs it into nine vec4s, `trace.wgsl` shades it on both the ray query and
  the software path (they only differ in `trace()`).
- There is no node system in FundaCAD 2 yet, so none was touched.

## Fields

| Socket              | `Finish` field                                                       | Document key                              |
| ------------------- | -------------------------------------------------------------------- | ----------------------------------------- |
| Base Color          | `base_color`                                                         | `color`                                   |
| Metallic            | `metallic`                                                           | `metalness`                               |
| Roughness           | `roughness` (shared by reflection and transmission, as in Blender 4) | `roughness`                               |
| IOR                 | `ior`                                                                | `ior`                                     |
| Transmission Weight | `transmission_weight`                                                | `transmissionWeight`                      |
| (volume absorption) | `absorption_color`, `absorption_distance`                            | `attenuationColor`, `attenuationDistance` |
| (thin walled)       | `thin_walled`                                                        | `thinWalled`                              |
| Subsurface Weight   | `subsurface_weight`                                                  | `subsurfaceWeight`                        |
| Subsurface Radius   | `subsurface_radius` (RGB)                                            | `subsurfaceRadius`                        |
| Subsurface Scale    | `subsurface_scale` (model units, mm)                                 | `subsurfaceScale`                         |
| Coat Weight         | `coat_weight`                                                        | `clearcoat`                               |
| Coat Roughness      | `coat_roughness`                                                     | `clearcoatRoughness`                      |
| Thin Film Thickness | `film_thickness` (nm, 0 for none)                                    | `iridescenceThickness`                    |
| Thin Film IOR       | `film_ior`                                                           | `iridescenceIor`                          |
| Emission Strength   | `emission_strength` (Emission Color is the base colour)              | `emissive` (0 to 1, times 4)              |
| Alpha               | `alpha`                                                              | `opacity`                                 |

The film lies on the surface under the coat. Its colour is an Airy sum fitted to the CIE curves, `film.wgsl` in the
tracer crate, which the realtime view shares. FundaCAD 1's `iridescence` is only a strength, it is kept and not drawn.

The Material tab edits `subsurfaceRadius` through the Subsurface colour row, shown once Subsurface Weight is above 0:
one slider per channel from 0.01 to 1, and a swatch of the radius over its largest channel, the tint the realtime view
wraps past the terminator.

The fields FundaCAD 1 already had keep their old document keys, so the core schema, the MCP server and FundaCAD 1
files read and write the same documents. New fields use the socket name in camelCase.

Migration: an old document's starter glasses (`m-glass`, `m-glass-frosted`, `m-glass-tinted`, `m-diamond`,
`m-acrylic`) were see through by `opacity`. Without a `transmissionWeight` they now read as transmission 1 and alpha 1.
A material of the user's own with `opacity` keeps it as alpha, and an explicit `transmissionWeight` always wins. Every
missing field takes its default.

## Tracer

- Glass: GGX microfacet reflection and refraction with the exact dielectric Fresnel, a visible normal sample whose
  weight is Smith's G1 of the outgoing direction, total internal reflection, Beer absorption inside a solid from the
  absorption colour at its distance, and dispersion as before. `thinWalled` passes light straight through a sheet,
  tinted by the base colour, with no bending or absorption.
- Subsurface: a random walk inside the mesh (Chiang et al. 2016, the coefficients Cycles uses), isotropic scattering,
  the distance drawn from one channel and weighted over all three, up to 256 steps with Russian roulette after 16.
  The path enters through a cosine lobe with the chance the specular lets in and leaves through a white Lambertian
  surface where the next event estimation runs. Chosen over a diffusion profile because the tracer already traces
  every ray in hardware or its own BVH, so a walk costs only rays, gets thin walls and corners right, and needs no
  per mesh precomputation. It needs a closed mesh; a ray that leaves an open one is dropped.
- The math is mirrored on the CPU in `crates/fundacad-tracer/src/bsdf.rs` with unit tests.

## Raster

- A body with transmission or alpha below 1 draws after the opaque ones, blended, without depth writes: its
  reflections and frost at the Fresnel's share, the rest of what is behind it showing through.
- Subsurface wraps the diffuse light past the terminator, deepening the colour there, like the printed look's plastic.

## Presets

Glass clear, frosted and tinted, diamond and clear acrylic transmit instead of fading. Wax, soft plastic (skin like)
and jade use subsurface.

## Later

- The node editor (separate item): graphs compile to WGSL calling the BSDF as standalone functions, fed by these
  socket names. The BSDF pieces in `trace.wgsl` (`fresnel`, `vndf`, `d_ggx`, `g1`, `bsdf_eval`, `walk`) are already
  free functions of their inputs, no material struct lookups inside, so a compiled graph can call them.
- Separate Emission Color, sheen and specular tint in the editor, transmission roughness apart from roughness, and
  shadow rays that see through glass.
