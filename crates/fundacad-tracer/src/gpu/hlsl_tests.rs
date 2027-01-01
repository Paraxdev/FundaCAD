use super::*;
use naga::back::hlsl;
use std::path::PathBuf;

/// The HLSL wgpu's DX12 backend hands its compiler, with wgpu's options.
fn to_hlsl(src: &str, model: hlsl::ShaderModel) -> String {
    let module = naga::front::wgsl::parse_str(src).expect("the kernel parses");
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("the kernel validates");
    let options = hlsl::Options { shader_model: model, ..Default::default() };
    let mut out = String::new();
    hlsl::Writer::new(&mut out, &options, &hlsl::PipelineOptions::default())
        .write(&module, &info, None)
        .expect("naga writes HLSL");
    out
}

/// FXC from the Windows SDK, the compiler DX12 falls back to without DXC.
fn fxc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("FXC") {
        return Some(PathBuf::from(p));
    }
    let root = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut kits: Vec<_> =
        std::fs::read_dir(&root).ok()?.flatten().map(|e| e.path().join("x64").join("fxc.exe")).collect();
    kits.sort();
    kits.into_iter().rev().find(|p| p.is_file())
}

fn fxc_compiles(hlsl: &str, entry: &str, name: &str) {
    let Some(fxc) = fxc() else {
        eprintln!("no fxc.exe, {name} checked by naga only");
        return;
    };
    let dir = std::env::temp_dir().join(format!("fundacad-fxc-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.hlsl"));
    std::fs::write(&file, hlsl).unwrap();
    let out = std::process::Command::new(&fxc)
        .args(["/nologo", "/T", "cs_5_1", "/E", entry, "/Ges", "/Fo"])
        .arg(dir.join(format!("{name}.cso")))
        .arg(&file)
        .output()
        .expect("fxc runs");
    if std::env::var_os("KEEP_HLSL").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(
        out.status.success(),
        "fxc rejects {name}:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

const ALL: Extras = Extras { rich: true, draws: Draws::Patterns, wear: true, lobes: true, printed: true };

fn with(draws: Draws) -> Extras {
    Extras { draws, ..Extras::default() }
}

#[test]
fn the_software_kernels_compile_for_dx12_fxc() {
    let resolve = include_str!("../resolve.wgsl");
    let glow = format!("{resolve}\n{}", include_str!("../resolve_bloom.wgsl"));
    let funda = crate::funda::source(false);
    let kernels = [
        ("trace", trace_source(Path::Software, false, Extras::default()), "main"),
        ("trace-rich", trace_source(Path::Software, false, RICH_ONLY), "main"),
        ("trace-pictures", trace_source(Path::Software, false, with(Draws::Pictures)), "main"),
        ("trace-both", trace_source(Path::Software, false, Extras { rich: true, ..with(Draws::Pictures) }), "main"),
        ("trace-vectors", trace_source(Path::Software, false, with(Draws::Vectors)), "main"),
        ("trace-patterns", trace_source(Path::Software, false, with(Draws::Patterns)), "main"),
        ("trace-worn", trace_source(Path::Software, false, Extras { wear: true, ..Extras::default() }), "main"),
        ("trace-lobes", trace_source(Path::Software, false, Extras { lobes: true, ..Extras::default() }), "main"),
        ("trace-all", trace_source(Path::Software, false, ALL), "main"),
        ("photons", trace_source(Path::Software, false, Extras::default()), "photons"),
        ("cpu-trace", trace_source(Path::Software, true, RICH_ONLY), "main"),
        ("cpu-pictures", trace_source(Path::Software, true, Extras { rich: true, ..with(Draws::Pictures) }), "main"),
        ("cpu-all", trace_source(Path::Software, true, ALL), "main"),
        ("cpu-photons", trace_source(Path::Software, true, RICH_ONLY), "photons"),
        ("resolve", resolve.to_string(), "main"),
        ("glow", glow, "main_bloom"),
        ("funda-prep", funda.clone(), "prep"),
        ("funda-firefly", funda.clone(), "firefly"),
        ("funda-atrous", funda.clone(), "atrous"),
        ("funda-compose", funda, "compose"),
    ];
    // FXC takes minutes and close to 1 GB for one path tracing kernel, on one core.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let at_once = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 4));
    std::thread::scope(|s| {
        for _ in 0..at_once {
            s.spawn(|| {
                while let Some((name, src, entry)) =
                    kernels.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    fxc_compiles(&to_hlsl(src, hlsl::ShaderModel::V5_1), entry, name);
                }
            });
        }
    });
}

#[test]
fn the_ray_query_kernel_writes_hlsl() {
    for i in 0..super::KERNELS {
        let src = trace_source(Path::RayQuery, false, Extras::at(i));
        assert!(to_hlsl(&src, hlsl::ShaderModel::V6_5).contains("RayQuery"));
    }
}

#[test]
fn the_half_float_denoise_writes_hlsl() {
    let out = to_hlsl(&crate::funda::source(true), hlsl::ShaderModel::V6_2);
    assert!(out.contains("half4") || out.contains("float16_t4") || out.contains("vector<half, 4>"), "no half floats");
}

/// Note: the previews compile without optimizing in a debug build, and FXC fails on some code either way.
#[test]
fn the_node_preview_compiles_for_dx12_fxc() {
    fxc_compiles(&to_hlsl(&crate::graph_preview::shader_source(), hlsl::ShaderModel::V5_1), "main", "preview");
}

#[test]
fn the_displacement_compiles_for_dx12_fxc() {
    fxc_compiles(&to_hlsl(&crate::graph_heights::shader_source(), hlsl::ShaderModel::V5_1), "main", "displacement");
}
