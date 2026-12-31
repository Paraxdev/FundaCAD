// The Printed look of both renderers: how an FDM print's surface turns the light. The layers stack along world Z.
struct Printed {
  n: vec3<f32>,
  // Light kept out of the grooves between lines, and each layer's own slight tone.
  cavity: f32,
  rough: f32,
}

fn print_hash(i: f32) -> f32 {
  var h = bitcast<u32>(i32(i)) * 747796405u + 2891336453u;
  h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
  h = (h >> 22u) ^ h;
  return f32(h) * (1.0 / 4294967295.0);
}

// How much of a pattern survives at `per_px` periods to the pixel: whole above about 7 pixels a period, gone by
// 3, where it would beat against the pixel grid, leaving the averaged look of the lines in its place.
fn print_keep(per_px: f32) -> f32 {
  return 1.0 - smoothstep(0.15, 0.33, per_px);
}

// `n` is the outward normal. A sliced slope is a staircase: a riser one layer tall, its bead rounded out, then a
// tread, a share of 1 - nz^2 risers seen along the slope. Walls are all riser, flat tops all tread with their top
// infill, treads facing down droop as bridged strands do, and the face on the build plate is left smooth.
// `print` is the layer height, the build plate's height and the width of a line, `foot` how far world Z and the two
// infill diagonals, x + y and x - y, go in a pixel.
fn printed(print: vec3<f32>, world: vec3<f32>, n: vec3<f32>, foot: vec3<f32>) -> Printed {
  let h = print.x;
  let line_w = print.z;
  let nz = clamp(n.z, -1.0, 1.0);
  let up = vec3<f32>(0.0, 0.0, 1.0);
  // Taken from xy, not 1 - nz^2, which rounds above zero on a flat face whose xy are exactly zero.
  let side = min(length(n.xy), 1.0);
  let side2 = side * side;
  // A flat face has no outward side, any level direction stands in so nothing normalizes a zero vector.
  let out_h = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(n.x, n.y, 0.0) / max(side, 1e-6), side > 1e-4);
  let facing = select(-1.0, 1.0, nz >= 0.0);

  // Half a layer off, so a flat face at a whole number of layers falls mid tread and not on a seam.
  let t = world.z / h + 0.5;
  let layer = floor(t);
  let sp = t - layer;
  let per_layer = foot.x / h;
  let keep_l = print_keep(per_layer);
  // The bead's rounded edge and the step's corner both spread to at least a pixel.
  let soft = clamp(per_layer, 0.04, 0.5);

  let riser = side2;
  let rs = clamp(sp / max(riser, 1e-3), 0.0, 1.0) * 2.0 - 1.0;
  // The tilt flips across a groove, so it eases through flat over a pixel there instead of stepping.
  let groove_aa = clamp(per_layer * 2.0 / max(riser, 1e-3), 0.02, 1.0);
  // Past about 10 pixels a layer the bead's sharp profile gives way to its first harmonic, which cannot beat
  // against the pixel grid the way the groove's edges do.
  let smooth_bead = smoothstep(0.06, 0.15, per_layer);
  let sharp_tilt = rs * 0.62 * (1.0 - smoothstep(1.0 - groove_aa, 1.0, abs(rs)));
  let tilt = mix(sharp_tilt, 0.4 * sin(3.14159265 * rs), smooth_bead);
  let riser_n = out_h * sqrt(1.0 - tilt * tilt) + up * tilt;
  var tread_w = smoothstep(riser - soft, riser + soft, sp);
  tread_w = tread_w * (1.0 - smoothstep(1.0 - soft, 1.0 + soft * 0.5, sp));
  tread_w = select(tread_w, 1.0, riser < 1e-3);
  // Seen through a riser the slope looks mostly like the riser's own face.
  tread_w = select(tread_w, 0.0, side2 > 0.999);
  // A riser thinner than about a pixel, or steps too close to draw, read as the smooth slope.
  let steps = smoothstep(0.7, 2.0, riser / max(per_layer, 1e-5)) * keep_l;
  let groove = mix(rs * rs * rs * rs * rs * rs, 1.0 / 7.0 - 0.2 * cos(3.14159265 * rs), smooth_bead);

  // Infill and bridged strands run on the diagonals, turned a quarter each layer.
  let odd = fract(layer * 0.5) > 0.25;
  let diag = select(vec3<f32>(0.70710678, 0.70710678, 0.0), vec3<f32>(0.70710678, -0.70710678, 0.0), odd);
  let across = dot(world.xy, diag.xy) / line_w;
  let per_line = select(foot.y, foot.z, odd) * 0.70710678 / line_w;
  let keep_i = print_keep(per_line);
  let strand = floor(across);
  let is = (across - strand) * 2.0 - 1.0;

  let overhang = smoothstep(0.35, 0.8, -nz);
  let on_plate = nz < -0.99 && abs(world.z - print.y) < h * 0.5;

  var lean = is * 0.3 * keep_i;
  var tread_cavity = 1.0 - 0.1 * mix(1.0 / 7.0, is * is * is * is * is * is, keep_i);
  if (facing < 0.0) {
    // A bridged strand sags between its ends and each one sags its own way.
    let sag = (print_hash(strand + layer * 131.0) - 0.5) * 0.5;
    lean = (is * 0.55 + sag) * keep_i;
    tread_cavity = 1.0 - mix(0.12, 0.25 * is * is * is * is + 0.12 * abs(sag), keep_i);
  }
  let tread_n = normalize(up * facing + diag * lean);

  let riser_cavity = 1.0 - (0.28 + 0.2 * overhang) * mix(1.0 / 7.0, groove, keep_l);
  let riser_n_kept = normalize(mix(out_h, riser_n, keep_l));
  let stair_n = normalize(mix(riser_n_kept, tread_n, tread_w));
  let smooth_n = normalize(n + diag * lean * (1.0 - riser));
  let pn = normalize(mix(smooth_n, select(stair_n, normalize(mix(n, riser_n, keep_l)), side2 > 0.999), steps));
  let shown_tread = mix(1.0 - riser, tread_w, steps);
  var cavity = mix(riser_cavity, tread_cavity, shown_tread);
  cavity = cavity * (1.0 + (print_hash(layer) - 0.5) * 0.05 * keep_l) * (1.0 - 0.22 * overhang);
  var rough = mix(0.34, 0.46, 1.0 - keep_l * (1.0 - shown_tread));
  rough = mix(rough, 0.68, overhang);
  // The beads turn the normal faster than the pixels sample it, so the highlight widens instead of breaking into rings.
  let spread = 0.4 * smoothstep(0.05, 0.3, max(per_layer, per_line * shown_tread));
  rough = sqrt(rough * rough + spread * spread);
  if (on_plate) {
    return Printed(n, 1.0, 0.22);
  }
  return Printed(pn, cavity, rough);
}
