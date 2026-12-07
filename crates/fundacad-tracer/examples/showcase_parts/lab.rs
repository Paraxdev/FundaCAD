//! SHOW_LAB: each scene traced to a few low sample counts and a reference, every denoiser run on the same samples,
//! with error figures over the whole frame and over edge pixels, edge crops and a side by side per sample count.

use super::*;
use fundacad_tracer::denoise::{self, Input};
use std::path::Path;

struct Shot {
    tag: String,
    hdr: Vec<f32>,
    ms: f64,
}

fn trace_to(t: &mut Tracer, n: u32) {
    t.set_cap(n);
    while !t.done() {
        t.trace_for(Duration::from_millis(250));
        if let Some(f) = t.fault() {
            panic!("lab: {f}");
        }
    }
}

/// SHOW_LAB_ENGINES names filter, oidn, funda, or a funda variant such as funda:s8:f6:g (sigma 8, firefly 6, glass
/// left raw).
fn engines() -> Vec<String> {
    env("SHOW_LAB_ENGINES", "filter,funda,oidn").split(',').map(str::to_string).collect()
}

fn run_engine(tag: &str, input: &Input) -> (Vec<f32>, String, Option<String>) {
    let engine = match tag {
        "filter" => Engine::Filter,
        "oidn" => Engine::Oidn,
        "funda" => Engine::Funda,
        _ => {
            let mut o = fundacad_tracer::funda::Options::default();
            for part in tag.split(':').skip(1) {
                match &part[..1] {
                    "s" => o.sigma = part[1..].parse().unwrap(),
                    "f" => o.firefly = part[1..].parse().unwrap(),
                    "g" => o.glass_raw = true,
                    "n" => o.glass_normal = part[1..].parse().unwrap(),
                    _ => panic!("lab variant {part}"),
                }
            }
            let c = input.gpu.as_ref().unwrap().denoise(input, Quality::High, o).unwrap();
            return (c, "Funda variant".into(), None);
        }
    };
    let (c, by, note) = denoise::run(input, Quality::High, Tuning { engine, ..Tuning::default() });
    (c, format!("{by:?}"), note)
}

/// Pixels next to a change of surface: a hit against a miss, a depth jump, a crease, or another face.
fn edge_mask(i: &Input) -> Vec<bool> {
    let (w, h) = (i.width, i.height);
    let n = |p: usize| [i.normal[p * 3], i.normal[p * 3 + 1], i.normal[p * 3 + 2]];
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        v.map(|x| x / l)
    };
    let mut raw = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            let mut e = i.surface.as_ref().is_some_and(|g| g[p][2] < 0.999);
            for (dx, dy) in [(1i64, 0i64), (0, 1)] {
                let (qx, qy) = (x as i64 + dx, y as i64 + dy);
                if qx >= w as i64 || qy >= h as i64 {
                    continue;
                }
                let q = qy as usize * w + qx as usize;
                let (zp, zq) = (i.depth[p], i.depth[q]);
                if (zp > 0.0) != (zq > 0.0) || (zp > 0.0 && (zp - zq).abs() > 0.02 * zp.min(zq)) {
                    e = true;
                }
                let (a, b) = (unit(n(p)), unit(n(q)));
                if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < 0.95 {
                    e = true;
                }
                if let Some(g) = &i.surface {
                    if g[p][0] != g[q][0] {
                        e = true;
                    }
                }
                if e {
                    raw[p] = true;
                    raw[q] = true;
                }
            }
        }
    }
    raw
}

fn err_map(a: &[u8], b: &[u8]) -> Vec<f32> {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(p, q)| (0..3).map(|k| (p[k] as f32 - q[k] as f32).abs() / 255.0).fold(0.0, f32::max))
        .collect()
}

fn rmse(e: &[f32], mask: Option<&[bool]>) -> f64 {
    let (mut s, mut n) = (0.0f64, 0usize);
    for (k, v) in e.iter().enumerate() {
        if mask.is_none_or(|m| m[k]) {
            s += (*v as f64).powi(2);
            n += 1;
        }
    }
    (s / n.max(1) as f64).sqrt()
}

/// The share of masked pixels off the reference by more than 0.1, the spots a viewer sees.
fn spots(e: &[f32], mask: &[bool]) -> f64 {
    let n = mask.iter().filter(|m| **m).count().max(1);
    e.iter().zip(mask).filter(|(v, m)| **m && **v > 0.1).count() as f64 / n as f64
}

fn upscale(rgba: &[u8], w: u32, x0: u32, y0: u32, side: u32, k: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((side * k * side * k * 4) as usize);
    for y in 0..side * k {
        for x in 0..side * k {
            let i = (((y0 + y / k) * w + x0 + x / k) * 4) as usize;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    out
}

/// The `count` windows of `side` pixels with the most edge error, apart from each other.
fn worst(err: &[f32], mask: &[bool], w: u32, h: u32, side: u32, count: usize) -> Vec<(u32, u32)> {
    let step = side / 2;
    let mut cands = vec![];
    let mut y = 0;
    while y + side <= h {
        let mut x = 0;
        while x + side <= w {
            let mut s = 0.0;
            for yy in y..y + side {
                for xx in x..x + side {
                    let p = (yy * w + xx) as usize;
                    if mask[p] {
                        s += err[p].max(0.02) - 0.02;
                    }
                }
            }
            cands.push((s, x, y));
            x += step;
        }
        y += step;
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(u32, u32)> = vec![];
    for (_, x, y) in cands {
        if out.iter().all(|(ox, oy)| x.abs_diff(*ox) >= side || y.abs_diff(*oy) >= side) {
            out.push((x, y));
        }
        if out.len() == count {
            break;
        }
    }
    out
}

pub fn run(t: &mut Tracer, out: &Path, name: &str, w: u32, h: u32) {
    let dir = out.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let spps: Vec<u32> = env("SHOW_LAB_SPP", "16,64").split(',').map(|s| s.parse().unwrap()).collect();
    let ref_spp: u32 = env("SHOW_LAB_REF", "4096").parse().unwrap();
    // The guides are kept only for a denoised frame, and the FundaCAD pipelines only for a denoise that may take them.
    t.set_denoise(Quality::High);
    t.set_denoise_tuning(Tuning { engine: Engine::Funda, ..Tuning::default() });
    let mut snaps = vec![];
    for &spp in &spps {
        trace_to(t, spp);
        let input = t.denoise_input_now();
        let mut shots = vec![Shot { tag: "raw".into(), hdr: input.color.clone(), ms: 0.0 }];
        for tag in engines() {
            let ts = Instant::now();
            let (c, by, note) = run_engine(&tag, &input);
            let ms = ts.elapsed().as_secs_f64() * 1e3;
            if let Some(n) = note {
                eprintln!("{name} {spp} {tag}: {n}");
            }
            eprintln!("{name} {spp} {tag}: {by} {ms:.0} ms");
            shots.push(Shot { tag: tag.replace(':', "-"), hdr: c, ms });
        }
        snaps.push((spp, shots));
    }
    let ts = Instant::now();
    trace_to(t, ref_spp);
    eprintln!("{name}: reference {ref_spp} spp in {:.1} s", ts.elapsed().as_secs_f64());
    let ri = t.denoise_input_now();
    let tm = |c: &[f32]| denoise::tone_map(&c.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>());
    let reference = tm(&ri.color);
    save(&dir.join("ref.png"), w, h, &reference);
    let mask = edge_mask(&ri);
    let mut md = String::new();
    let k = (h / 360).max(1);
    for (spp, shots) in &snaps {
        let imgs: Vec<(String, Vec<u8>)> = shots.iter().map(|s| (s.tag.to_string(), tm(&s.hdr))).collect();
        for ((tag, img), s) in imgs.iter().zip(shots) {
            save(&dir.join(format!("{spp}-{tag}.png")), w, h, img);
            let e = err_map(img, &reference);
            let line = format!(
                "| {name} | {spp} | {tag} | {:.4} | {:.4} | {:.4} | {:.4} | {:.0} |",
                rmse(&e, None),
                rmse(&e, Some(&mask)),
                spots(&e, &mask),
                spots(&e, &mask.iter().map(|m| !m).collect::<Vec<_>>()),
                s.ms
            );
            println!("{line}");
            md.push_str(&line);
            md.push('\n');
        }
        // Crops where any denoiser is furthest off at edges.
        let mut worst_err = vec![0.0f32; (w * h) as usize];
        for (tag, img) in &imgs {
            if tag != "raw" {
                for (a, b) in worst_err.iter_mut().zip(err_map(img, &reference)) {
                    *a = a.max(b);
                }
            }
        }
        let side = 64;
        let up = 3;
        let mut tiles = vec![];
        for (x0, y0) in worst(&worst_err, &mask, w, h, side, 4) {
            for (tag, img) in imgs.iter().chain(std::iter::once(&("ref".to_string(), reference.clone()))) {
                let mut c = upscale(img, w, x0, y0, side, up);
                draw_text(&mut c, side * up, side * up, [0.04, 0.07], tag, 1);
                tiles.push(c);
            }
        }
        let cols = imgs.len() as u32 + 1;
        let (sheet, sw, sh) = tile(&tiles, side * up, side * up, cols, 4);
        save(&dir.join(format!("{spp}-crops.png")), sw, sh, &sheet);
        let mut halves = vec![];
        for (tag, img) in imgs.iter().chain(std::iter::once(&(format!("ref {ref_spp}"), reference.clone()))) {
            let mut s = shrink(img, w, h, 2);
            let label =
                if tag.starts_with("ref") { tag.to_uppercase() } else { format!("{} {spp}", tag.to_uppercase()) };
            draw_text(&mut s, w / 2, h / 2, [0.03, 0.06], &label, k);
            halves.push(s);
        }
        let (sheet, sw, sh) = tile(&halves, w / 2, h / 2, 3, 6);
        save(&dir.join(format!("{spp}-side.png")), sw, sh, &sheet);
    }
    let mut all = std::fs::read_to_string(out.join("lab.md")).unwrap_or_else(|_| {
        "| Scene | spp | Denoiser | RMSE | Edge RMSE | Edge spots | Flat spots | ms |\n|---|---|---|---|---|---|---|---|\n"
            .to_string()
    });
    all.push_str(&md);
    std::fs::write(out.join("lab.md"), all).unwrap();
}
