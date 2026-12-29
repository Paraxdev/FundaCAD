use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use gpui_wgpu::wgpu;
use serde_json::{json, Value};

use super::super::{compile, Program, CHANNEL, CONST, MATH, OUT_HEIGHT};
use super::*;
use crate::viewport::shader_graph::{layout, Graph, MATH_GROUPS, MATH_OPS};

/// A graph of `nodes` whose `from` feeds the Material node's `input`.
fn graph(nodes: Value, input: &str, from: &str) -> Graph {
    let mut all = nodes.as_array().unwrap().clone();
    all.push(json!({"id": "bsdf", "type": "principled", "in": {input: from}}));
    all.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    Graph::of_json(&json!({"nodes": all, "output": "out"})).unwrap()
}

fn codes(p: &Program) -> Vec<f32> {
    (0..p.ops()).map(|i| p.0[1 + 2 * i][0]).collect()
}

#[test]
fn every_operation_and_mode_folds_known_values_and_compiles_varying_ones() {
    let kinds = MATH_OPS
        .iter()
        .map(|op| ("math", "a", json!({"op": op, "clamp": "clamped"})))
        .chain(BLEND_MODES.iter().map(|m| ("blend", "a", json!({"mode": m}))))
        .chain(REMAP_KINDS.iter().map(|k| ("remap", "value", json!({"kind": k, "steps": 3}))))
        .chain(["invert", "huesat", "brightness", "gamma", "curve"].map(|k| (k, "color", json!({}))));
    for (kind, input, params) in kinds {
        let fixed = graph(json!([{"id": "n", "type": kind, "params": params}]), "baseColor", "n");
        assert!(codes(&compile(&fixed)).iter().all(|c| !CODES.contains(c)), "{kind} {params} is known before the GPU");
        let nodes =
            json!([{"id": "s", "type": "noise"}, {"id": "n", "type": kind, "params": params, "in": {input: "s"}}]);
        let p = compile(&graph(nodes, "baseColor", "n"));
        let used = codes(&p);
        assert!(used.len() > 2 && (used.contains(&MATH) || used.iter().any(|c| CODES.contains(c))), "{kind} {params}");
    }
}

#[test]
fn the_new_codes_are_in_the_interpreter_and_not_in_the_ones_kept_for_others() {
    for code in CODES {
        assert!(fundacad_tracer::GRAPH_WGSL.contains(&format!("case {code}u")) || code == SHADE, "op {code}");
        assert!(!(40.0..50.0).contains(&code), "{code}");
    }
    assert_eq!(MATH_OPS.len(), PLAIN.len() + FURTHER.len());
    assert!(MATH_OPS.iter().all(|op| PLAIN.contains(op) != FURTHER.contains(op)));
    assert_eq!(MATH_GROUPS.iter().map(|g| g.1).sum::<usize>(), MATH_OPS.len());
}

#[test]
fn a_node_of_one_input_shows_no_second_and_the_curve_holds_rows_for_its_plot() {
    let keys = |op: &str| {
        let g = graph(json!([{"id": "n", "type": "math", "params": {"op": op}}]), "roughness", "n");
        g.node("n").unwrap().inputs().iter().map(|i| i.key).collect::<Vec<_>>()
    };
    assert_eq!(keys("add"), ["a", "b"]);
    assert_eq!(keys("sqrt"), ["a"]);
    assert_eq!(keys("smoothmin"), ["a", "b", "soft"]);
    assert_eq!(keys("compare"), ["a", "b", "tolerance"]);
    assert_eq!(keys("wrap"), ["a", "b", "low"]);
    let g = graph(json!([{"id": "n", "type": "curve"}]), "baseColor", "n");
    let rows = layout::rows(g.node("n").unwrap());
    let plots = rows.iter().filter(|r| matches!(r, layout::Row::Plot(_))).count();
    assert_eq!(plots, usize::from(layout::PLOT_ROWS));
    assert_eq!(rows.iter().filter(|r| matches!(r, layout::Row::Point)).count(), 1);
}

/// No edges, and a camera 100 mm before the middle of shader_patterns_tests.rs' body, z up.
const HOST: &str = "
fn graph_edge(i: u32) -> vec4f { return vec4f(0.0); }
fn graph_camera() -> GCam {
  return GCam(vec3f(110.0, -91.0, 32.0), 0.0, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), vec2f(0.5, 0.4));
}";
const STRIDE: usize = 32;
const MAIN: &str = r#"
@group(0) @binding(1) var<storage, read> program: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> results: array<f32>;
@group(0) @binding(3) var graph_pictures: texture_2d_array<f32>;
var<private> at_case: u32;

fn graph_op(i: u32) -> vec4f {
  return program[at_case + i];
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3u) {
  at_case = id.x * 32u;
  results[id.x] = graph_run(vec3f(0.3, -0.2, 0.7), vec3f(0.0, 0.0, 1.0), vec3f(0.0, 0.0, 1.0)).height.x;
}
"#;

fn now<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

struct Built {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
}

fn build(main: &str) -> Option<Built> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = fundacad_tracer::graph_preview::backends();
    let instance = wgpu::Instance::new(desc);
    let adapter = now(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) = now(adapter.request_device(&Default::default())).ok()?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(format!("{}\n{HOST}\n{main}", fundacad_tracer::GRAPH_WGSL).into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    Some(Built { device, queue, pipeline })
}

/// What each program writes as height, from the interpreter the renderers run. None without a GPU.
pub(in crate::viewport) fn on_gpu(main: &str, programs: &[f32], cases: usize) -> Option<Vec<f32>> {
    // Each shader is compiled once: the older DirectX compiler, all a Windows runner has, takes over a minute on it.
    static SHADERS: Mutex<BTreeMap<String, Arc<OnceLock<Option<Mutex<Built>>>>>> = Mutex::new(BTreeMap::new());
    let shader = SHADERS.lock().unwrap_or_else(PoisonError::into_inner).entry(main.into()).or_default().clone();
    // One test at a time on a device, as a poll on another thread can take this one's map callback.
    let built = shader.get_or_init(|| build(main).map(Mutex::new)).as_ref()?;
    let built = built.lock().unwrap_or_else(PoisonError::into_inner);
    let Built { device, queue, pipeline } = &*built;
    let buffer = |size: u64, usage| {
        device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false })
    };
    let input =
        buffer(std::mem::size_of_val(programs) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
    let bytes: Vec<u8> = programs.iter().flat_map(|v| v.to_le_bytes()).collect();
    queue.write_buffer(&input, 0, &bytes);
    let size = 4 * cases as u64;
    let results = buffer(size, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(size, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let pictures = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = pictures.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 1, resource: input.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: results.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&view) },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(cases as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&results, 0, &read, 0, size);
    queue.submit([encoder.finish()]);
    let slice = read.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU answers");
    let data = slice.get_mapped_range().expect("mapped");
    Some(data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.next() % 100_000) as f32 / 100_000.0
    }

    /// A value from `lo` to `hi`, or in a wild case one of the awkward ones.
    fn value(&mut self, wild: bool, lo: f32, hi: f32) -> f32 {
        const AWKWARD: [f32; 12] = [0.0, 1.0, -1.0, 0.5, 1e-12, -1e-12, 1e9, -1e9, 1e30, -1e30, 1e5, 100.0];
        if wild && self.next().is_multiple_of(2) {
            AWKWARD[(self.next() % AWKWARD.len() as u64) as usize]
        } else {
            self.between(lo, hi)
        }
    }
}

struct Case {
    name: String,
    want: f32,
    scale: f32,
    /// How far apart two answers one step apart lie, for the operations that jump.
    period: f32,
    wild: bool,
}

/// Puts `ops` behind a step that takes channel `c` of register `from` and writes it, scaled to about 1, as height.
fn push(programs: &mut Vec<f32>, mut ops: Vec<([f32; 4], [f32; 4])>, from: f32, c: usize, scale: f32) {
    let mut unit = [0.0; 4];
    unit[c] = 1.0;
    ops.push(([CHANNEL, 20.0, from, 0.0], unit));
    ops.push(([OUT_HEIGHT, 0.0, 20.0, 0.0], [1.0, scale, 0.0, 0.0]));
    let start = programs.len();
    programs.extend([ops.len() as f32, 0.0, 0.0, 0.0]);
    for (h, k) in ops {
        programs.extend(h);
        programs.extend(k);
    }
    programs.resize(start + STRIDE * 4, 0.0);
}

fn constant(dst: f32, v: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    ([CONST, dst, 0.0, 0.0], v)
}

fn case(name: String, want: f32, period: f32, wild: bool) -> Case {
    Case { name, want, scale: 1.0 / want.abs().max(1.0), period, wild }
}

#[test]
fn the_interpreter_agrees_with_the_cpu_and_stays_finite_on_awkward_values() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let (mut programs, mut cases) = (Vec::new(), Vec::new());
    let steps = (0..25)
        .map(|op| (SHADE, op))
        .chain((0..BLEND_MODES.len()).map(|m| (BLEND, m)))
        .chain((0..4).map(|m| (COLOR, m)))
        .chain((0..REMAP_KINDS.len()).map(|k| (REMAP_T, k)))
        .chain([(LINEAR, 1)]);
    for (code, op) in steps {
        for round in 0..48 {
            let wild = round % 2 == 1;
            let (lo, hi) = if code == SHADE || code == REMAP_T { (-4.0, 4.0) } else { (0.0, 1.0) };
            let mut four = || std::array::from_fn::<f32, 4, _>(|_| random.value(wild, lo, hi));
            let (a, b) = (four(), four());
            let t = random.value(wild, 0.0, 1.0);
            let (steps, held) = ((random.next() % 6 + 1) as f32, (random.next() % 2) as f32);
            let k = [2.0, op as f32, steps, held];
            let c = (random.next() % 3) as usize;
            let want = eval(code, a, b, t, k)[c];
            assert!(want.is_finite(), "{code} {op}: {a:?} {b:?} {t}");
            let period = match (code, op) {
                (SHADE, 14 | 16) => b[c].abs(),
                (SHADE, 15) => (b[c] - t).abs(),
                (SHADE, 17) => b[c].abs(),
                _ => 0.0,
            };
            let case = case(format!("{code} {op}: a {a:?} b {b:?} t {t} k {k:?}"), want, period, wild);
            let ops = vec![constant(0.0, a), constant(1.0, b), constant(2.0, [t; 4]), ([code, 3.0, 0.0, 1.0], k)];
            push(&mut programs, ops, 3.0, c, case.scale);
            cases.push(case);
        }
    }
    for round in 0..96 {
        let wild = round % 2 == 1;
        let count = 2 + random.next() % 7;
        let text: Vec<String> =
            (0..count).map(|_| format!("{}:{}", random.between(0.0, 1.0), random.between(0.0, 1.0))).collect();
        let points = shader_curve::points(Some(&text.join(";")));
        let x = std::array::from_fn::<f32, 4, _>(|_| random.value(wild, -0.2, 1.2));
        let c = (random.next() % 3) as usize;
        let y = points[0].1;
        let mut ops = vec![constant(0.0, x), constant(3.0, [y, y, y, 1.0])];
        let mut so_far = [y, y, y, 1.0];
        for (x0, x1, p) in shader_curve::segments(&points) {
            let k = [x1, p[1], p[2], p[3]];
            ops.push(([CURVE, 3.0, 0.0, x0], k));
            so_far = curve_step(so_far, x, x0, k);
        }
        let case = case(format!("curve {points:?} at {x:?}"), so_far[c], 0.0, wild);
        push(&mut programs, ops, 3.0, c, case.scale);
        cases.push(case);
    }
    let Some(got) = on_gpu(MAIN, &programs, cases.len()) else {
        eprintln!("no GPU, the interpreter is not checked against the CPU");
        return;
    };
    let mut wrong = Vec::new();
    for (case, got) in cases.iter().zip(got) {
        assert!(got.is_finite() && got.abs() <= 1e4, "{}: {got}", case.name);
        let apart = (got - case.want * case.scale).abs();
        let jumped = case.period > 0.0 && (apart - case.period * case.scale).abs() < 4e-3;
        // Past a few units f32 division on the GPU lands a step off, so awkward values are only held finite.
        if !case.wild && apart > 4e-3 && !jumped {
            wrong.push(format!("{}: {got} not {}", case.name, case.want * case.scale));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}
