use std::cell::{Cell, RefCell};

wit_bindgen::generate!({ world: "app", path: "../../wit" });

use fundacad::app::host;
use fundacad::app::types::Failure;

thread_local! {
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
    static RENDERS: Cell<u32> = const { Cell::new(0) };
    /// What the next view event runs before it hangs.
    static ARMED: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_last(s: String) {
    LAST.with(|l| *l.borrow_mut() = s);
}

fn says<T>(r: Result<T, Failure>, ok: impl FnOnce(T) -> String) -> String {
    match r {
        Ok(v) => format!("ok:{}", ok(v)),
        Err(Failure::Refused(g)) => format!("refused:{g}"),
        Err(Failure::Failed(m)) => format!("failed:{m}"),
    }
}

fn run(c: &str) {
    let (verb, arg) = c.split_once(':').unwrap_or((c, ""));
    let last = match verb {
        "count" => {
            COUNT.set(COUNT.get() + 1);
            host::invalidate("panel");
            return;
        }
        "spin" => loop {
            std::hint::black_box(());
        },
        "then-spin" => {
            run(arg);
            run("spin");
            return;
        }
        "arm" => {
            ARMED.set(Some(arg.into()));
            return;
        }
        "grow" => {
            let v = vec![1u8; 300 << 20];
            format!("grew {}", std::hint::black_box(v).len())
        }
        "doc" => says(host::doc_read(), |s| s),
        "param" => says(host::param_get(arg), |s| s),
        "selection" => says(host::selection_get(), |s| s),
        "placement" => says(host::selection_placement(), |p| p.unwrap_or_else(|| "none".into())),
        "popup" => says(host::view_popup(Some(arg).filter(|a| !a.is_empty())), |_| String::new()),
        "param-set" => says(host::param_set("width", "5"), |_| String::new()),
        "tool" => says(host::tool_start(arg), |_| String::new()),
        "panel" => says(host::panel_open(arg), |_| String::new()),
        "menu" => match arg {
            "many" => {
                let mut said = "ok".to_string();
                for i in 0..20 {
                    if let Err(Failure::Failed(m)) = host::menu_register(&format!("m{i}"), "probe.menu") {
                        said = format!("failed at {i}: {m}");
                        break;
                    }
                }
                said
            }
            _ => says(host::menu_register(arg, "probe.menu"), |_| String::new()),
        },
        "outline" => says(host::body_outline(arg), |id| id.to_string()),
        "keeps" => says(host::doc_data_get(), |d| d.unwrap_or_else(|| "none".into())),
        "keep" => {
            let big = format!("\"{}\"", "x".repeat(1 << 20));
            let value = match arg {
                "drop" => None,
                "big" => Some(big.as_str()),
                _ => Some(arg),
            };
            says(host::doc_data_set(value, "probe.keep"), |_| String::new())
        }
        "sheet" => says(host::sheet_open(arg), |_| String::new()),
        "sheet-close" => {
            host::sheet_close(arg);
            "closed".into()
        }
        "save" => says(host::file_save(arg, b"page"), |id| id.to_string()),
        "http" | "http-key" | "http-host" => {
            let header = match verb {
                "http-key" => ("Authorization", "Bearer {secret:token}"),
                "http-host" => ("Host", "other.example.com"),
                _ => ("X-Probe", "1"),
            };
            says(
                host::http_send(&host::HttpRequest {
                    method: "GET".into(),
                    url: arg.into(),
                    headers: vec![(header.0.into(), header.1.into())],
                    body: Vec::new(),
                    timeout_ms: 5000,
                }),
                |id| id.to_string(),
            )
        }
        "bytes" => match host::reply_bytes(arg.parse().unwrap_or(0)) {
            Some(b) => format!("bytes:{}", String::from_utf8_lossy(&b)),
            None => "bytes none".into(),
        },
        "cancel" => {
            host::job_cancel(arg.parse().unwrap_or(0));
            return;
        }
        "key" => says(host::secret_ask("token", "probe.key", arg), |id| id.to_string()),
        "key-has" => host::secret_has("token").to_string(),
        "key-forget" => says(host::secret_forget("token"), |_| String::new()),
        "programs" => says(host::program_list(), |id| id.to_string()),
        "program-pick" => says(host::program_pick(), |id| id.to_string()),
        "start" => {
            let mut parts = arg.split('|');
            let id = parts.next().unwrap_or_default();
            let args: Vec<host::ProgramArg> = parts
                .map(|p| match p.strip_prefix('@') {
                    Some(file) => host::ProgramArg::File(file.into()),
                    None => host::ProgramArg::Text(p.into()),
                })
                .collect();
            says(host::program_start(id, &args, true), |id| id.to_string())
        }
        "info" => says(host::doc_info(), |s| s),
        "export" => says(host::doc_export(arg), |id| id.to_string()),
        "mover" => says(host::mover_register(), |_| String::new()),
        "view" => says(host::view_register(arg, arg == "hovers"), |_| String::new()),
        "overlay" => says(host::view_overlay(arg), |_| String::new()),
        "tool-edit" => says(host::tool_edit(arg), |_| String::new()),
        "replace" => {
            let feature = if arg == "bad" { "" } else { "f3" };
            let at = r#"{"origin":[1,2,3],"zAxis":[0,0,1]}"#;
            says(host::shape_replace(feature, "probe-gen", r#"{"size":6}"#, at, "probe.move"), |id| id.to_string())
        }
        "panel-close" => {
            host::panel_close(arg);
            "closed".into()
        }
        "insert" => {
            let (generator, params, placement, label) = match arg {
                "undeclared" => ("other", "{}".to_string(), None, "probe.shape"),
                "big" => ("probe-gen", format!("{{\"x\":\"{}\"}}", "x".repeat(70_000)), None, "probe.shape"),
                "array" => ("probe-gen", "[1]".to_string(), None, "probe.shape"),
                "bad-json" => ("probe-gen", "{".to_string(), None, "probe.shape"),
                "bad-place" => ("probe-gen", "{}".to_string(), Some(r#"{"origin":[0,0]}"#), "probe.shape"),
                "label" => ("probe-gen", "{}".to_string(), None, &*"l".repeat(300).leak()),
                "placed" => (
                    "probe-gen",
                    r#"{"size":5}"#.to_string(),
                    Some(r#"{"origin":[1,2,3],"zAxis":[0,0,1]}"#),
                    "probe.shape",
                ),
                "many" => {
                    let mut said = "ok:".to_string();
                    for i in 0..20 {
                        if let Err(Failure::Failed(m)) = host::shape_insert("probe-gen", "{}", None, "probe.shape") {
                            said = format!("failed at {i}: {m}");
                            break;
                        }
                    }
                    set_last(said);
                    return;
                }
                _ => ("probe-gen", r#"{"size":5}"#.to_string(), None, "probe.shape"),
            };
            says(host::shape_insert(generator, &params, placement, label), |id| id.to_string())
        }
        "asset" => says(host::assets_read(arg), |b| b.len().to_string()),
        "file" => match std::fs::read_to_string(arg) {
            Ok(_) => "file ok".into(),
            Err(_) => "file err".into(),
        },
        "env" => format!("env {}", std::env::vars().count()),
        "set" => {
            let (k, v) = arg.split_once('=').unwrap_or((arg, ""));
            says(host::settings_set(k, v), |_| String::new())
        }
        "get" => host::settings_get(arg).unwrap_or_else(|| "none".into()),
        "many" => {
            let mut said = "ok:".to_string();
            for i in 0..300 {
                if let Err(Failure::Failed(m)) = host::settings_set(&format!("k{i}"), "1") {
                    said = format!("failed at {i}: {m}");
                    break;
                }
            }
            said
        }
        "big" => says(host::settings_set("big", &format!("\"{}\"", "x".repeat(70_000))), |_| String::new()),
        "register" => says(host::command_register(arg, "probe.label"), |_| String::new()),
        "timer" => host::timer_every(arg.parse().unwrap_or(1)).to_string(),
        "notify" => {
            host::notify(arg);
            "notified".into()
        }
        "notify-with" => {
            let args: Vec<(String, String)> = (0..12).map(|i| (format!("a{i}"), "v".repeat(10_000))).collect();
            host::notify_with(arg, &args, host::NoteTone::Error);
            "notified".into()
        }
        "sleep" => {
            std::thread::sleep(std::time::Duration::from_secs(3600));
            "woke".into()
        }
        "now" => {
            let t = std::time::Instant::now();
            format!("now {}", t.elapsed().as_secs())
        }
        "flood" => {
            for _ in 0..5000 {
                host::notify(&"n".repeat(10_000));
                host::log(&"l".repeat(10_000));
                host::invalidate(&"s".repeat(10_000));
                let _ = host::tool_start(&"t".repeat(10_000));
            }
            "flooded".into()
        }
        "fill" => {
            let mut said = "ok:".to_string();
            for i in 0..40 {
                let v = format!("\"{}\"", "x".repeat(60_000));
                if let Err(Failure::Failed(m)) = host::settings_set(&format!("f{i}"), &v) {
                    said = format!("failed at {i}: {m}");
                    break;
                }
            }
            said
        }
        other => format!("unknown {other}"),
    };
    set_last(last);
}

struct Probe;

impl Guest for Probe {
    fn activate(locale: String) -> Result<(), String> {
        if locale == "fail" {
            return Err("probe refuses".into());
        }
        host::command_register("probe.count", "probe.count").map_err(|_| "register failed".to_string())?;
        set_last(format!("activated {locale}"));
        Ok(())
    }

    fn render(surface: String) -> String {
        match surface.as_str() {
            "spin" => {
                run("spin");
                unreachable!()
            }
            "last" => LAST.with(|l| l.borrow().clone()),
            "count" => COUNT.get().to_string(),
            "renders" => RENDERS.get().to_string(),
            "library" => r#"{"type":"column","id":"root","label":"probe.library","children":[
                {"type":"choice","id":"size","label":"probe.size","field":"size","style":"chips","default":"M5",
                 "options":[{"value":"M3","label":"M3"},{"value":"M5","label":"M5"}]},
                {"type":"summary","id":"spec","rows":[{"label":"probe.pitch","value":"0.8 mm"}]},
                {"type":"button","id":"insert","label":"probe.insert","style":"primary"}]}"#
                .into(),
            "noisy" => {
                host::notify("from render");
                let _ = host::settings_set("a", "123");
                let _ = host::secret_forget("token");
                host::invalidate("panel");
                "noisy".into()
            }
            _ => {
                RENDERS.set(RENDERS.get() + 1);
                format!(
                    r#"{{"type":"column","id":"root","children":[{{"type":"label","id":"n","text":"{}"}},{{"type":"button","id":"inc","label":"probe.inc"}}]}}"#,
                    COUNT.get()
                )
            }
        }
    }

    fn on_event(e: Event) {
        match e {
            Event::Command(c) => run(&c),
            Event::Ui(u) => {
                if u.surface == "view" && u.action == "down" {
                    host::view_claim();
                }
                if let Some(c) = ARMED.take().filter(|_| u.surface == "view") {
                    run(&format!("then-spin:{c}"));
                }
                set_last(format!("ui {} {} {} {}", u.surface, u.node, u.action, u.value))
            }
            Event::Timer(id) => set_last(format!("timer {id}")),
            Event::Reply(r) => set_last(format!("reply {} {} {}", r.request, r.ok, r.body)),
            Event::LocaleChanged(l) => set_last(format!("locale {l}")),
            _ => {}
        }
    }

    fn deactivate() {
        set_last("deactivated".into());
    }
}

export!(Probe);
