//! Time and peak memory of handing the tracer a big mesh, and of its denoise. Env: FUNDACAD_TEST_ADAPTER, BENCH_STAGED,
//! BENCH_FULL, BENCH_PATH rq|sw, BENCH_MTRIS (million triangles), BENCH_ROUNDS, BENCH_DENOISE=<scene>.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use fundacad_tracer::{BodyDesc, Mesh, PageMaterial, Quality, Tracer, TracerOptions};

fn set(k: &str) -> bool {
    std::env::var_os(k).is_some()
}

fn num(k: &str, d: f64) -> f64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

fn options() -> TracerOptions {
    TracerOptions {
        software: std::env::var("BENCH_PATH").is_ok_and(|p| p == "sw"),
        adapter: common::adapter(),
        staged: set("BENCH_STAGED"),
        full: set("BENCH_FULL"),
        ..Default::default()
    }
}

fn hills(mtris: f64) -> Mesh {
    let n = (mtris * 5e5).sqrt() as u32;
    let mut m = Mesh::default();
    for y in 0..=n {
        for x in 0..=n {
            let (u, v) = (x as f32 / n as f32 * 2.0 - 1.0, y as f32 / n as f32 * 2.0 - 1.0);
            m.positions.push([u, v, 0.1 * (u * 9.0).sin() * (v * 7.0).cos()]);
            m.normals.push([0.0, 0.0, 1.0]);
        }
    }
    for y in 0..n {
        for x in 0..n {
            let a = y * (n + 1) + x;
            let b = a + n + 1;
            m.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    m
}

/// Memory of this process in MB, now and at its peak: resident on Linux and Windows, footprint on macOS.
#[cfg(target_os = "linux")]
fn memory() -> (f64, f64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let of = |k: &str| {
        let l = s.lines().find(|l| l.starts_with(k)).unwrap_or("");
        l.split_whitespace().nth(1).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
    };
    (of("VmRSS"), of("VmHWM"))
}

#[cfg(windows)]
fn memory() -> (f64, f64) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(p: isize, c: *mut [usize; 9], size: u32) -> i32;
    }
    // cb and faults, peak and current working set, four pool counts, pagefile and its peak.
    let mut c = [0usize; 9];
    c[0] = 72;
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, 72) };
    (c[7] as f64 / 1048576.0, c[8] as f64 / 1048576.0)
}

#[cfg(target_os = "macos")]
fn memory() -> (f64, f64) {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, info: *mut [u64; 64]) -> i32;
        fn getpid() -> i32;
    }
    // rusage_info_v4 after its 16 byte uuid: phys_footprint is word 7, lifetime_max_phys_footprint word 28.
    let mut i = [0u64; 64];
    unsafe { proc_pid_rusage(getpid(), 4, &mut i) };
    (i[2 + 7] as f64 / 1048576.0, i[2 + 28] as f64 / 1048576.0)
}

fn denoise(scene: &str) {
    let mut t = Tracer::new(options()).expect("adapter");
    let (w, h) = (num("BENCH_W", 1280.0) as u32, num("BENCH_H", 720.0) as u32);
    t.resize(w, h);
    t.set_cap(16);
    common::build(&mut t, scene, Some((w, h)));
    while t.step() {
        t.wait().expect("the GPU finished");
    }
    let input = t.denoise_input_now();
    let gpu = input.gpu.clone().expect("the denoise's kernels");
    let mut took = vec![];
    let mut out = vec![];
    for _ in 0..num("BENCH_ROUNDS", 12.0) as u32 {
        let s = Instant::now();
        out = gpu.denoise(&input, Quality::High, Default::default()).expect("a denoise");
        took.push(s.elapsed().as_secs_f64() * 1e3);
    }
    took.sort_by(f64::total_cmp);
    println!(
        "{} {scene} {w}x{h} full={} denoise p50 {:.1} ms best {:.1}",
        t.adapter(),
        set("BENCH_FULL"),
        took[took.len() / 2],
        took[0]
    );
    if let Ok(p) = std::env::var("BENCH_OUT") {
        let at = std::path::Path::new(&p);
        if let Ok(was) = std::fs::read(at) {
            let was: Vec<f32> = was.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            let shown = |v: f32| (v / (1.0 + v)).max(0.0).powf(1.0 / 2.2) * 255.0;
            let d: Vec<f32> = was.iter().zip(&out).map(|(a, b)| (shown(*a) - shown(*b)).abs()).collect();
            let over = d.iter().filter(|d| **d > 1.0).count() as f64 / d.len() as f64;
            let mean = d.iter().sum::<f32>() / d.len() as f32;
            println!(
                "  against {p}: mean {mean:.4} of 255, worst {:.2}, over one step {:.5}%",
                d.iter().fold(0f32, |a, b| a.max(*b)),
                over * 100.0
            );
        } else {
            std::fs::write(at, out.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }
}

fn main() {
    if let Ok(scene) = std::env::var("BENCH_DENOISE") {
        return denoise(&scene);
    }
    let mesh = hills(num("BENCH_MTRIS", 4.0));
    let mut t = Tracer::new(options()).expect("adapter");
    let mut matrix = [0.0; 16];
    (0..4).for_each(|k| matrix[k * 5] = 1.0);
    let mut took = vec![];
    let start = memory();
    for r in 0..num("BENCH_ROUNDS", 5.0) as u32 {
        let key = format!("m{r}");
        let body = BodyDesc {
            id: "b".into(),
            key: key.clone(),
            matrix,
            visible: true,
            materials: vec![PageMaterial::default()],
            ..Default::default()
        };
        t.set_bodies(vec![body]);
        let m = mesh.clone();
        t.add_mesh(&key, m);
        let s = Instant::now();
        t.apply();
        let cpu = s.elapsed().as_secs_f64() * 1e3;
        t.wait().expect("the GPU finished");
        took.push((s.elapsed().as_secs_f64() * 1e3, cpu));
    }
    assert_eq!(t.fault(), None);
    took.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mid = took[took.len() / 2];
    let (now, peak) = memory();
    println!(
        "{} {:?} staged={} {:.1}M tris: apply and wait {:.0} ms (apply {:.0}), MB start {:.0} now {now:.0} peak {peak:.0}",
        t.adapter(),
        t.path(),
        set("BENCH_STAGED"),
        mesh.indices.len() as f64 / 3e6,
        mid.0,
        mid.1,
        start.0
    );
}
