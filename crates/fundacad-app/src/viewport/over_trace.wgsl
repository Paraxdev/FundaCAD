// The overlay layer blends into a target cleared to alpha 0, which leaves its colour premultiplied. GPUI takes the
// texture it paints as straight alpha, so the samples are averaged and divided back out here.

@group(0) @binding(0) var layer: texture_multisampled_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let at = vec2<i32>(frag.xy);
  let n = textureNumSamples(layer);
  var sum = vec4<f32>(0.0);
  for (var i = 0u; i < n; i++) {
    sum += textureLoad(layer, at, i32(i));
  }
  let c = sum / f32(n);
  if (c.a <= 0.0) {
    return vec4<f32>(0.0);
  }
  return vec4<f32>(c.rgb / c.a, c.a);
}
