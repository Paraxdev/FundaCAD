// The bakes studio_look.rs reads back: the key light's depth, and the contact darkness seen from under the floor.

struct Bake {
  view_proj: mat4x4<f32>,
  // x: the floor's height, y: its reach.
  floor: vec4<f32>,
}

@group(0) @binding(0) var<uniform> bake: Bake;

struct Out {
  @builtin(position) clip: vec4<f32>,
  @location(0) height: f32,
}

@vertex
fn vs_bake(@location(0) position: vec3<f32>) -> Out {
  return Out(bake.view_proj * vec4<f32>(position, 1.0), position.z);
}

// contactShadow.ts: darkest where a body touches the floor, gone at the reach.
@fragment
fn fs_contact(in: Out) -> @location(0) vec4<f32> {
  let k = 1.0 - clamp((in.height - bake.floor.x) / max(bake.floor.y, 1e-6), 0.0, 1.0);
  return vec4<f32>(k, in.height - bake.floor.x, 0.0, 1.0);
}
