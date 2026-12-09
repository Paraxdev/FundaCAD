// bounce.rs: a batch of probes' cube faces, captured side by side, projected to L1 SH. Column `info.x + i` takes the
// batch's probe i, rows 0 to 2 its red, green and blue, row 3 how much of the room it sees, x -1 there when it stands
// inside a body. The surfaces' room light is darkened by the share of the room the probe sees, so a pocket does not
// bounce the light of a room it hides. `project` mirrors bounce.rs's CPU twin, keep them alike. hdr.wgsl is appended.

struct Project {
  info: vec4<f32>,
}

@group(0) @binding(0) var<uniform> pr: Project;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var room_atlas: texture_2d<f32>;

const Y0: f32 = 0.282095;
const Y1: f32 = 0.488603;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn forward(f: u32) -> vec3<f32> {
  if (f == 0u) { return vec3<f32>(1.0, 0.0, 0.0); }
  if (f == 1u) { return vec3<f32>(-1.0, 0.0, 0.0); }
  if (f == 2u) { return vec3<f32>(0.0, 1.0, 0.0); }
  if (f == 3u) { return vec3<f32>(0.0, -1.0, 0.0); }
  if (f == 4u) { return vec3<f32>(0.0, 0.0, 1.0); }
  return vec3<f32>(0.0, 0.0, -1.0);
}

fn face_up(f: u32) -> vec3<f32> {
  if (f < 4u) { return vec3<f32>(0.0, 0.0, 1.0); }
  return vec3<f32>(0.0, 1.0, 0.0);
}

@fragment
fn fs_project(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let slot = i32(floor(frag.x - pr.info.x));
  let row = u32(floor(frag.y));
  let res = i32(pr.info.y);
  var sum = vec4<f32>(0.0);
  var room = vec4<f32>(0.0);
  var seen_room = 0.0;
  var back = 0.0;
  var total = 0.0;
  for (var f = 0u; f < 6u; f++) {
    let fw = forward(f);
    let right = cross(fw, face_up(f));
    let up = cross(right, fw);
    for (var y = 0; y < res; y++) {
      for (var x = 0; x < res; x++) {
        let s = vec2<f32>((f32(x) + 0.5) / f32(res) * 2.0 - 1.0, 1.0 - (f32(y) + 0.5) / f32(res) * 2.0);
        let side = 2.0 / f32(res);
        let w = side * side / pow(1.0 + dot(s, s), 1.5);
        let d = normalize(fw + right * s.x + up * s.y);
        let at = vec2<i32>(i32(f) * res + x, slot * res + y);
        let seen = textureLoad(atlas, at, 0);
        let lit = max(finite(seen.rgb), vec3<f32>(0.0));
        let from_room = max(finite(textureLoad(room_atlas, at, 0).rgb), vec3<f32>(0.0));
        var value = 0.0;
        var by_room = 0.0;
        if (row < 3u) {
          value = select(select(lit.b, lit.g, row == 1u), lit.r, row == 0u);
          by_room = select(select(from_room.b, from_room.g, row == 1u), from_room.r, row == 0u);
        } else {
          value = select(0.0, 1.0, seen.w < 0.5);
        }
        let y4 = vec4<f32>(Y0, Y1 * d.y, Y1 * d.z, Y1 * d.x) * w;
        sum += y4 * value;
        room += y4 * by_room;
        seen_room += select(0.0, w, seen.w < 0.5);
        back += select(0.0, w, seen.w > 1.5);
        total += w;
      }
    }
  }
  if (row == 3u && back / total > pr.info.z) {
    return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
  }
  return sum + room * (seen_room / total);
}
