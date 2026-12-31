//! Times a file import end to end through the real worker, the way the app runs it: the `import` request, the
//! import feature added to an empty document, and the rebuild that brings every body's mesh back.
//!   cargo run -p fundacad-client --release --example import_bench -- <file> [--tol 0.1] [--timeout 900]
//! The worker runs with `FUNDACAD_BENCH_PHASES=1`, so its own phases arrive on stderr as `[engine] [bench] ...` lines.
//! One JSON line out with the client side numbers and both processes' peak memory.

use fundacad_client::transfer::import::{import_features, import_fields};
use fundacad_client::{Client, Event, Options, WorkerCommand};
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

#[cfg(windows)]
fn peak_memory() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        faults: u32,
        peak_working_set: usize,
        rest: [usize; 7],
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } == 0 {
        return 0;
    }
    c.peak_working_set as u64
}

#[cfg(not(windows))]
fn peak_memory() -> u64 {
    0
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 10000.0).round() / 10.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().expect("import_bench <file> [--tol 0.1] [--timeout 900]").clone();
    let tol: f64 = flag(&args, "--tol").and_then(|t| t.parse().ok()).unwrap_or(0.1);
    let timeout = Duration::from_secs(flag(&args, "--timeout").and_then(|t| t.parse().ok()).unwrap_or(900));
    let format = std::path::Path::new(&path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .map(|e| if e == "stp" { "step".to_owned() } else { e })
        .unwrap_or_else(|| "step".into());

    let cmd = WorkerCommand::locate().expect("a worker beside the example").env("FUNDACAD_BENCH_PHASES", "1");
    let (client, events) =
        Client::spawn(cmd, Options { tolerance: tol, ..Options::default() }).expect("the worker starts");
    let mut doc = Map::new();
    doc.insert("parameters".into(), json!({}));
    doc.insert("features".into(), json!([]));
    client.load(doc).expect("the empty document loads");

    let began = Instant::now();
    let reply = client.request("import", import_fields(&path, &format, None)).unwrap_or_else(|r| {
        println!("{}", json!({"file": path, "error": r.message}));
        std::process::exit(1)
    });
    let import_ms = ms(began.elapsed());
    let shape_hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for k in ["color", "nodes", "parts"] {
            reply.get(k).map(Value::to_string).hash(&mut h);
        }
        format!("{:016x}", h.finish())
    };
    let features = import_features(&reply, &format, &path, &[]);
    let edited = Instant::now();
    client
        .edit(move |d| {
            d.get_mut("features").and_then(Value::as_array_mut).ok_or("no features")?.extend(features);
            Ok(())
        })
        .expect("the import feature is added");

    let deadline = began + timeout;
    let mut progress = 0usize;
    let mesh = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(Event::Mesh(m)) if !m.bodies.is_empty() => break m,
            Ok(Event::Mesh(_)) => {}
            Ok(Event::Progress { .. }) => progress += 1,
            Ok(Event::Partial { .. } | Event::Fit { .. } | Event::Stage { .. } | Event::Stopped { .. }) => {}
            Ok(Event::Failed { message, .. }) => {
                println!("{}", json!({"file": path, "import_ms": import_ms, "error": message}));
                std::process::exit(1)
            }
            Ok(Event::WorkerRestarted { cause, stderr_tail }) => {
                println!("{}", json!({"file": path, "import_ms": import_ms, "error": cause, "stderr": stderr_tail}));
                std::process::exit(1)
            }
            Ok(Event::WorkerStartFailed(e)) => panic!("{e}"),
            Err(_) => {
                println!("{}", json!({"file": path, "import_ms": import_ms, "timeout_s": timeout.as_secs()}));
                std::process::exit(2)
            }
        }
    };
    let rebuild_ms = ms(edited.elapsed());
    let mesh_hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for b in &mesh.bodies {
            (&b.id, &b.face_owners, &b.indices, &b.face_ids).hash(&mut h);
            b.positions.iter().for_each(|p| p.to_bits().hash(&mut h));
            Value::Object(b.fields.clone()).to_string().hash(&mut h);
        }
        format!("{:016x}", h.finish())
    };
    let t = &mesh.timing;
    let verts: usize = mesh.bodies.iter().map(|b| b.positions.len() / 3).sum();
    println!(
        "{}",
        json!({
            "file": path,
            "tolerance": tol,
            "bodies": mesh.bodies.len(),
            "triangles": mesh.triangles(),
            "vertices": verts,
            "import_ms": import_ms,
            "reply_hash": shape_hash,
            "rebuild_ms": rebuild_ms,
            "mesh_hash": mesh_hash,
            "engine_ms": ms(t.engine),
            "decode_ms": ms(t.decode),
            "reply_mib": (t.bytes as f64 / 1048576.0 * 10.0).round() / 10.0,
            "frames": t.frames,
            "progress_frames": progress,
            "total_ms": ms(began.elapsed()),
            "client_peak_mib": peak_memory() / 1048576,
        })
    );
    drop(client);
}
