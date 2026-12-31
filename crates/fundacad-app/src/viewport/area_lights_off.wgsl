// Stands in for area_lights.wgsl when FUNDACAD_REALTIME_AREA_LIGHTS=0 or its pipelines did not build: every lamp is
// a point and glowing bodies light nothing around them.

struct Ltc {
  f: vec3<f32>,
}

fn ltc_setup(n: vec3<f32>, v: vec3<f32>, rough: f32, f0: vec3<f32>) -> Ltc {
  return Ltc(f0);
}

fn area_lamp(i: i32, world: vec3<f32>, lt: Ltc, diffuse: vec3<f32>) -> vec4<f32> {
  return vec4<f32>(0.0);
}

fn emitters_on() -> bool {
  return false;
}

fn emitters_light(world: vec3<f32>, lt: Ltc, diffuse: vec3<f32>, ssr: vec4<f32>, rest: f32) -> vec3<f32> {
  return vec3<f32>(0.0);
}
