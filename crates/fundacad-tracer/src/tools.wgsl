// Calculate's further ops, Remap, Color blend, the color tools and Curve, in the kernels that hold vectors.wgsl.
// Every op gives a finite number for any finite input, app viewport/shader_tools.rs is the CPU copy.

const G_BIG: f32 = 1e9;

fn g_safe(a: vec4f) -> vec4f {
  return clamp(a, vec4f(-G_BIG), vec4f(G_BIG));
}
fn g_calc(op: u32, a: vec4f, b: vec4f, t: f32) -> vec4f {
  let zero = vec4f(0.0);
  let one = vec4f(1.0);
  let none = abs(b) < vec4f(1e-9);
  let d = select(b, one, none);
  switch op {
    case 0u: { return select(a / d, zero, none); }
    case 1u: {
      let bad = (a <= zero) | (b <= zero) | (abs(b - one) < vec4f(1e-6));
      return select(log(select(a, one, bad)) / log(select(b, vec4f(2.0), bad)), zero, bad);
    }
    case 2u: { return sqrt(max(a, zero)); }
    case 3u: { return abs(a); }
    case 4u: { return sign(a); }
    case 5u, 6u: {
      let flip = select(1.0, -1.0, op == 6u);
      let x = a * flip;
      let y = b * flip;
      if (t <= 1e-6) {
        return min(x, y) * flip;
      }
      let h = clamp(0.5 + 0.5 * (y - x) / t, zero, one);
      return (mix(y, x, h) - t * h * (one - h)) * flip;
    }
    case 7u: { return select(zero, one, a > b); }
    case 8u: { return select(zero, one, a < b); }
    case 9u: { return select(zero, one, abs(a - b) <= vec4f(max(t, 1e-5))); }
    case 10u: { return floor(a + 0.5); }
    case 11u: { return floor(a); }
    case 12u: { return ceil(a); }
    case 13u: { return a - floor(a); }
    case 14u: { return select(a - d * floor(a / d), zero, none); }
    // Wrap from t up to b.
    case 15u: {
      let range = b - vec4f(t);
      let flat_range = abs(range) < vec4f(1e-9);
      let w = select(range, one, flat_range);
      return select(a - w * floor((a - vec4f(t)) / w), vec4f(t), flat_range);
    }
    case 16u: {
      let l = abs(d);
      let m = a - 2.0 * l * floor(a / (2.0 * l));
      return select(l - abs(m - l), zero, none);
    }
    case 17u: { return select(floor(a / d + 0.5) * d, a, none); }
    case 18u: { return sin(clamp(a, vec4f(-1e5), vec4f(1e5))); }
    case 19u: { return cos(clamp(a, vec4f(-1e5), vec4f(1e5))); }
    case 20u: {
      let x = clamp(a, vec4f(-1e5), vec4f(1e5));
      let c = cos(x);
      let near = abs(c) < vec4f(1e-4);
      return clamp(sin(x) / select(c, vec4f(1e-4), near), vec4f(-1e4), vec4f(1e4));
    }
    case 21u: { return a + (b - a) * t; }
    case 22u: { return clamp(a, zero, one); }
    case 23u: { return select(atan2(a, select(b, one, (a == zero) & (b == zero))), zero, (a == zero) & (b == zero)); }
    case 24u: { return trunc(a); }
    default: { return a; }
  }
}
// Hue in turns, saturation and value of a color with no negative channel.
fn g_hsv(c0: vec3f) -> vec3f {
  let c = max(c0, vec3f(0.0));
  let hi = max(c.r, max(c.g, c.b));
  let d = hi - min(c.r, min(c.g, c.b));
  if (d <= 1e-9) {
    return vec3f(0.0, 0.0, hi);
  }
  var h: f32;
  if (hi == c.r) {
    h = (c.g - c.b) / d;
  } else if (hi == c.g) {
    h = (c.b - c.r) / d + 2.0;
  } else {
    h = (c.r - c.g) / d + 4.0;
  }
  return vec3f(fract(h / 6.0), d / hi, hi);
}
fn g_rgb(hsv: vec3f) -> vec3f {
  let k = fract(vec3f(hsv.x) + vec3f(1.0, 2.0 / 3.0, 1.0 / 3.0));
  let ramp = clamp(abs(k * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0));
  return hsv.z * mix(vec3f(1.0), ramp, hsv.y);
}
fn g_blend(mode: u32, a: vec3f, b: vec3f) -> vec3f {
  let one = vec3f(1.0);
  switch mode {
    case 1u: { return a * b; }
    case 2u: { return one - (one - a) * (one - b); }
    case 3u: { return select(2.0 * a * b, one - 2.0 * (one - a) * (one - b), a > vec3f(0.5)); }
    case 4u: { return a + b; }
    case 5u: { return a - b; }
    case 6u: { return min(a, b); }
    case 7u: { return max(a, b); }
    case 8u: { return abs(a - b); }
    case 9u: { return (one - 2.0 * b) * a * a + 2.0 * b * a; }
    case 10u, 11u, 12u, 13u: {
      let x = g_hsv(a);
      let y = g_hsv(b);
      if ((mode == 10u && y.y <= 0.0) || (mode == 11u && x.y <= 0.0)) {
        return a;
      }
      if (mode == 10u) { return g_rgb(vec3f(y.x, x.y, x.z)); }
      if (mode == 11u) { return g_rgb(vec3f(x.x, y.y, x.z)); }
      if (mode == 12u) { return g_rgb(vec3f(y.x, y.y, x.z)); }
      return g_rgb(vec3f(x.x, x.y, y.z));
    }
    default: { return b; }
  }
}
fn g_color(mode: u32, a: vec3f, b: vec3f, t: f32) -> vec3f {
  switch mode {
    case 0u: { return mix(a, vec3f(1.0) - a, clamp(t, 0.0, 1.0)); }
    // b is the hue turn, the saturation factor and the value factor.
    case 1u: {
      let x = g_hsv(a);
      return g_rgb(vec3f(x.x + b.x, clamp(x.y * b.y, 0.0, 1.0), x.z * max(b.z, 0.0)));
    }
    case 2u: { return (a - 0.5) * max(1.0 + t, 0.0) + 0.5 + b.x; }
    case 3u: {
      let low = a <= vec3f(0.0);
      return select(pow(min(select(a, vec3f(1.0), low), vec3f(1e4)), vec3f(clamp(b.x, 0.1, 5.0))), vec3f(0.0), low);
    }
    default: { return a; }
  }
}
// Remap's factor of a between b and t: k.y linear, smooth or stepped, k.z the steps, k.w holds linear to 0 to 1.
fn g_remap(a: vec4f, b: vec4f, t: f32, k: vec4f) -> vec4f {
  let range = vec4f(t) - b;
  let flat_range = abs(range) < vec4f(1e-9);
  let u = select((a - b) / select(range, vec4f(1.0), flat_range), vec4f(0.0), flat_range);
  let c = clamp(u, vec4f(0.0), vec4f(1.0));
  switch u32(k.y) {
    case 1u: { return c * c * (3.0 - 2.0 * c); }
    case 2u: {
      let n = max(floor(k.z), 1.0);
      return min(floor(c * (n + 1.0)), vec4f(n)) / n;
    }
    default: { return select(u, c, vec4<bool>(k.w > 0.5)); }
  }
}
// A curve's segment from x0, where the value so far stands, to (k.x, k.w) over the control values k.y and k.z, held
// past either end. Each color channel reads for itself.
fn g_curve(so_far: vec4f, a: vec4f, x0: f32, k: vec4f) -> vec4f {
  let s = (clamp(a.rgb, vec3f(-G_BIG), vec3f(G_BIG)) - x0) / max(k.x - x0, 1e-5);
  let u = clamp(s, vec3f(0.0), vec3f(1.0));
  let r = vec3f(1.0) - u;
  let y = so_far.rgb * r * r * r + 3.0 * k.y * r * r * u + 3.0 * k.z * r * u * u + k.w * u * u * u;
  return vec4f(select(so_far.rgb, y, s > vec3f(0.0)), so_far.w);
}
fn g_tools(op: u32, a0: vec4f, b0: vec4f, k: vec4f, t0: f32) -> vec4f {
  let a = g_safe(a0);
  let b = g_safe(b0);
  let t = clamp(t0, -G_BIG, G_BIG);
  switch op {
    case 50u: { return g_safe(g_calc(u32(k.y), a, b, t)); }
    case 51u: {
      let f = g_blend(u32(k.y), a.rgb, b.rgb);
      return g_safe(vec4f(max(mix(a.rgb, f, clamp(t, 0.0, 1.0)), vec3f(0.0)), a.w));
    }
    case 52u: { return g_safe(vec4f(max(g_color(u32(k.y), a.rgb, b.rgb, t), vec3f(0.0)), a.w)); }
    case 54u: { return g_safe(g_remap(a, b, t, k)); }
    // Times k.x, plus the rest of k.
    case 55u: { return g_safe(vec4f(a.rgb * k.x + k.yzw, a.w)); }
    default: { return a0; }
  }
}
