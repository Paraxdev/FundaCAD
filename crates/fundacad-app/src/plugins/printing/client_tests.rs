use serde_json::json;

use super::*;

fn u1() -> PrinterConfig {
    PrinterConfig {
        id: "u1".into(),
        name: "Shop".into(),
        host: "192.168.1.60".into(),
        port: 7125,
        kind: PrinterKind::MoonrakerU1,
        webcam_port: 80,
    }
}

fn map(v: serde_json::Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-printing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_fresh_install_writes_exactly_one_example_printer() {
    let dir = scratch("seed");
    let list = load(&dir).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "u1");
    assert!(list[0].name.starts_with("Example printer"));
    assert_eq!(list[0].host, "192.168.1.50");
    let on_disk = parse_registry(&std::fs::read_to_string(dir.join(REGISTRY)).unwrap()).unwrap();
    assert_eq!(on_disk, list);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_existing_list_is_read_and_never_reseeded() {
    let dir = scratch("keep");
    save(&dir, &[u1()]).unwrap();
    assert_eq!(load(&dir).unwrap(), vec![u1()]);
    std::fs::write(dir.join(REGISTRY), "[]").unwrap();
    assert!(load(&dir).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_list_lives_under_the_settings_folder() {
    let d = data_dir(Path::new("cfg"));
    assert_eq!(d, Path::new("cfg").join("plugin-data").join("FundaCAD.Printing"));
}

#[test]
fn a_list_from_before_webcam_port_reads_with_the_default() {
    let list = parse_registry(r#"[{"id":"a","name":"A","host":"10.0.0.2","port":7125,"kind":"Moonraker"}]"#).unwrap();
    assert_eq!(list[0].webcam_port, 80);
    assert_eq!(list[0].kind, PrinterKind::Moonraker);
    let odd = parse_registry(r#"[{"id":"b","host":"10.0.0.3","kind":"Other"}]"#).unwrap();
    assert_eq!((odd[0].kind, odd[0].port), (PrinterKind::MoonrakerU1, 0));
    assert_eq!(parse_registry("{}").unwrap_err().message, "printers.json: not a list");
    assert_eq!(parse_registry("nope").unwrap_err().code, Code::Config);
}

#[test]
fn the_list_is_stored_with_fundacad_1s_field_names() {
    let text = serde_json::to_value([u1()]).unwrap();
    assert_eq!(
        text,
        json!([{"id":"u1","name":"Shop","host":"192.168.1.60","port":7125,"kind":"MoonrakerU1","webcam_port":80}])
    );
}

#[test]
fn upsert_refuses_a_host_with_a_scheme_or_path() {
    let mut list = vec![u1()];
    for bad in ["http://10.0.0.1", "10.0.0.1/x", "a@b", "a b", ""] {
        let cfg = PrinterConfig { host: bad.into(), ..u1() };
        assert_eq!(upsert(&mut list, cfg).unwrap_err().code, Code::Config, "{bad}");
    }
    upsert(&mut list, PrinterConfig { name: "Renamed".into(), ..u1() }).unwrap();
    assert_eq!((list.len(), list[0].name.as_str()), (1, "Renamed"));
    let id = fresh_id(&list);
    upsert(&mut list, PrinterConfig { id, ..u1() }).unwrap();
    assert_eq!(list[1].id, "printer-1");
}

#[test]
fn the_requests_have_fundacad_1s_shapes() {
    let cfg = u1();
    assert_eq!(server_info(&cfg).url(), "http://192.168.1.60:7125/server/info");
    let st = status_query(&cfg);
    assert_eq!(
        (st.method, st.url().as_str()),
        ("GET", "http://192.168.1.60:7125/printer/objects/query?print_stats&virtual_sdcard&display_status")
    );
    assert_eq!(filaments_query(&cfg).path, "/printer/objects/query?print_task_config");
    assert_eq!(snapshot(&cfg).url(), "http://192.168.1.60:80/webcam/snapshot.jpg");

    let up = upload(&cfg, "part.gcode", b"G28".to_vec());
    assert_eq!((up.method, up.path.as_str(), up.timeout), ("POST", "/server/files/upload", UPLOAD_TIMEOUT));
    let Body::Form(parts) = &up.body else { panic!("not a form") };
    assert_eq!(parts[0], Part { name: "print".into(), value: PartValue::Text("false".into()) });
    assert_eq!(parts[1].name, "file");

    let opts = StartOpts { bed_level: true, flow_calibrate: false, time_lapse_camera: true };
    let start = start_local_print(&cfg, "part.gcode", &[(0, 2), (1, 0)], opts);
    assert_eq!(start.path, "/server/files/start_local_print");
    assert_eq!(
        start.body,
        Body::Json(json!({"path":"part.gcode","options":{"map_table":"[[0,2],[1,0]]","bed_level":1,"flow_calibrate":0,
            "time_lapse_camera":1}}))
    );
    let plain = print_start(&cfg, "a b.gcode");
    assert_eq!((plain.method, plain.path.as_str()), ("POST", "/printer/print/start?filename=a%20b.gcode"));
}

#[test]
fn a_remote_name_is_a_bare_gcode_file() {
    assert_eq!(remote_file_name("my part (2).gcode"), "my_part__2_.gcode");
    assert_eq!(remote_file_name("../x"), ".._x.gcode");
    assert_eq!(map_table_string(&[]), "[]");
}

#[test]
fn the_form_body_is_multipart() {
    let parts = vec![
        Part { name: "print".into(), value: PartValue::Text("false".into()) },
        Part {
            name: "file".into(),
            value: PartValue::File {
                filename: "a.gcode".into(),
                mime: "application/octet-stream".into(),
                bytes: b"G1".to_vec(),
            },
        },
    ];
    let body = String::from_utf8(form_body(&parts, "XX")).unwrap();
    assert_eq!(
        body,
        "--XX\r\nContent-Disposition: form-data; name=\"print\"\r\n\r\nfalse\r\n--XX\r\nContent-Disposition: form-data; \
         name=\"file\"; filename=\"a.gcode\"\r\nContent-Type: application/octet-stream\r\n\r\nG1\r\n--XX--\r\n"
    );
}

#[test]
fn the_replies_parse() {
    let probe = parse_probe(&map(json!({"result":{"klippy_connected":true,"klippy_state":"ready",
        "moonraker_version":"v0.9"}})));
    assert_eq!(probe, ProbeInfo { online: true, klippy_state: "ready".into(), moonraker_version: "v0.9".into() });
    assert!(!parse_probe(&Map::new()).online);

    let st = parse_status(&map(json!({"result":{"status":{"print_stats":{"state":"printing","filename":"a.gcode",
        "print_duration":12.5,"total_duration":20},"virtual_sdcard":{"progress":0.256}}}})));
    assert_eq!(st.state, "printing");
    assert_eq!(st.filename, "a.gcode");
    assert_eq!((st.progress, st.print_duration, st.total_duration), (0.256, 12.5, 20.));
    assert_eq!(parse_status(&Map::new()).state, "unknown");

    let heads = parse_filaments(&map(json!({"result":{"status":{"print_task_config":{
        "filament_vendor":["Polymaker","",""],"filament_type":["PLA","PETG",""],"filament_sub_type":["Matte"],
        "filament_color_rgba":["ff0000FF","#00ff00ff","zz"],"filament_exist":[true,false,true]}}}})))
    .unwrap();
    assert_eq!(heads.len(), 3);
    assert_eq!(
        heads[0],
        ToolheadFilament {
            index: 0,
            vendor: "Polymaker".into(),
            material: "PLA".into(),
            sub_type: "Matte".into(),
            color: "#FF0000".into(),
            present: true,
        }
    );
    assert_eq!((heads[1].color.as_str(), heads[1].present), ("#00FF00", false));
    assert_eq!(heads[2].color, "#808080");
    assert_eq!(parse_filaments(&Map::new()).unwrap_err().code, Code::Protocol);
}

#[test]
fn the_start_reply_tells_busy_from_a_nozzle_mismatch() {
    assert_eq!(interpret_start_reply(&map(json!({"state":"success"}))), None);
    let busy = interpret_start_reply(&map(json!({"state":"busy"}))).unwrap();
    assert_eq!((busy.code, busy.message.as_str()), (Code::Busy, "printer is busy"));
    let code = |m: &str| interpret_start_reply(&map(json!({"state":"error","message":m}))).unwrap().code;
    assert_eq!(code("Printer not ready"), Code::Busy);
    assert_eq!(code("Nozzle 0.6 does not match"), Code::NozzleMismatch);
    assert_eq!(code("bad file"), Code::Rejected);
}

#[test]
fn the_status_line_reads_as_fundacad_1s() {
    let st = |state: &str, p: f64| PrintStatus {
        state: state.into(),
        filename: "a.gcode".into(),
        progress: p,
        print_duration: 0.,
        total_duration: 0.,
    };
    assert_eq!(status_line(&st("printing", 0.426)).as_deref(), Some("Printing a.gcode, 43%"));
    assert_eq!(status_line(&st("paused", 1.)).as_deref(), Some("Paused a.gcode, 100%"));
    assert_eq!(status_line(&st("complete", 1.)), None);
    assert!(st("paused", 0.).running() && !st("standby", 0.).running());
}

#[test]
fn every_failure_reads_with_its_reason() {
    let e = |code, m: &str| fail(code, m);
    assert_eq!(
        send_failure(&e(Code::Unreachable, "Connection refused (os error 10061)")),
        "Printer not reachable, is it on? Connection refused (os error 10061)"
    );
    assert_eq!(send_failure(&e(Code::Busy, "printer is busy")), "Printer is busy, job not sent: printer is busy");
    assert_eq!(send_failure(&e(Code::NozzleMismatch, "0.6 vs 0.4")), "Nozzle mismatch, 0.6 vs 0.4");
    assert_eq!(send_failure(&e(Code::Rejected, "upload failed: HTTP 500")), "Print rejected: upload failed: HTTP 500");
    assert_eq!(reach_failure(&e(Code::Protocol, "HTTP 404")), "Can't reach the printer: HTTP 404");
    assert_eq!(
        reach_failure(&e(Code::Config, "8.8.8.8 is not on the local network")),
        "Printer setup: 8.8.8.8 is not on the local network"
    );
}

#[test]
fn an_http_failure_keeps_the_status_and_what_the_printer_said() {
    let r = |status, body: &str| Response { status, content_type: None, body: body.as_bytes().to_vec() };
    assert_eq!(require_ok(&r(200, ""), Code::Rejected, "upload failed"), Ok(()));
    assert_eq!(
        require_ok(&r(503, "  "), Code::Protocol, "/server/info").unwrap_err().message,
        "/server/info: HTTP 503"
    );
    let e = require_ok(&r(400, "{\"error\":\"no space\"}"), Code::Rejected, "upload failed").unwrap_err();
    assert_eq!((e.code, e.message.as_str()), (Code::Rejected, "upload failed: HTTP 400, {\"error\":\"no space\"}"));
    assert!(json_of(&r(200, "<html>")).unwrap_err().message.starts_with("the reply is not JSON"));
}

#[test]
fn a_reply_that_is_not_an_image_says_so() {
    let r = |status, ct: Option<&str>, body: &[u8]| Response {
        status,
        content_type: ct.map(Into::into),
        body: body.to_vec(),
    };
    assert_eq!(image_of(&r(200, Some("image/jpeg"), b"\xff\xd8")), Ok(&b"\xff\xd8"[..]));
    assert_eq!(image_of(&r(404, None, b"")), Err("HTTP 404".into()));
    assert_eq!(image_of(&r(200, Some("text/html"), b"<p>")), Err("reply was not an image (text/html)".into()));
    assert_eq!(
        image_of(&r(200, Some("application/json; charset=utf-8"), b"{}")),
        Err("reply was not an image (application/json)".into())
    );
    assert!(image_of(&r(200, Some("application/problem+json"), b"{}")).is_err());
    assert_eq!(image_of(&r(200, None, b"")), Err("reply was empty".into()));
}

#[test]
fn only_an_html_or_json_reply_is_called_not_an_image() {
    let r = |ct: Option<&str>| Response { status: 200, content_type: ct.map(Into::into), body: b"JFIF".to_vec() };
    for ct in [None, Some("application/octet-stream"), Some("text/plain"), Some("image/jpeg; q=1"), Some("")] {
        assert_eq!(image_of(&r(ct)), Ok(&b"JFIF"[..]), "{ct:?}");
    }
}

#[test]
fn a_slot_matches_by_material_then_colour() {
    let head = |i, m: &str, c: &str, present| ToolheadFilament {
        index: i,
        vendor: String::new(),
        material: m.into(),
        sub_type: String::new(),
        color: c.into(),
        present,
    };
    let heads = [head(0, "PLA", "#FF0000", true), head(1, "PETG", "#00FF00", true), head(2, "PLA", "#0000FF", false)];
    let slot = |m: Option<&str>, c: &str| LogicalSlot {
        index: 0,
        name: "s".into(),
        color: c.into(),
        material: m.map(Into::into),
    };
    assert_eq!(auto_match(&slot(Some("petg"), "#FF0000"), &heads), 1);
    assert_eq!(auto_match(&slot(None, "#10F010"), &heads), 1);
    assert_eq!(auto_match(&slot(None, "#0000FF"), &heads), 0, "an empty toolhead is not picked while one is loaded");
    assert_eq!(toolhead_label(&heads[2]), "3: PLA (empty)");
    assert_eq!(toolhead_label(&head(1, "", "#000000", true)), "2: Toolhead 2");
}

#[test]
fn a_corrupt_list_is_reported_and_never_overwritten() {
    let dir = scratch("corrupt");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(REGISTRY), "[{\"id\":").unwrap();
    assert_eq!(load(&dir).unwrap_err().code, Code::Config);
    let e = edit(&dir, |list| upsert(list, u1())).unwrap_err();
    assert!(e.message.starts_with(REGISTRY), "{}", e.message);
    assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), "[{\"id\":");
    assert!(edit(&dir, |list| {
        list.clear();
        Ok(())
    })
    .is_err());
    assert_eq!(std::fs::read_to_string(dir.join(REGISTRY)).unwrap(), "[{\"id\":");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_reads_what_is_on_disk_first() {
    let dir = scratch("edit");
    save(&dir, &[u1()]).unwrap();
    let other = PrinterConfig { id: "b".into(), host: "10.0.0.9".into(), ..u1() };
    let list = edit(&dir, |list| upsert(list, other.clone())).unwrap();
    assert_eq!(list, vec![u1(), other.clone()]);
    assert_eq!(load(&dir).unwrap(), list);
    let list = edit(&dir, |list| {
        list.retain(|p| p.id != "u1");
        Ok(())
    })
    .unwrap();
    assert_eq!(load(&dir).unwrap(), list);
    assert_eq!(list, vec![other]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_out_of_range_reads_as_none_and_is_refused() {
    let list = parse_registry(
        r#"[{"id":"a","host":"10.0.0.2","port":70000},{"id":"b","host":"10.0.0.2","port":-1},{"id":"c","host":"10.0.0.2","port":80.5,"webcam_port":"x"}]"#,
    )
    .unwrap();
    assert!(list.iter().all(|p| p.port == 0));
    assert_eq!(list[2].webcam_port, 0);
    assert!(resolve(&list, "a").unwrap_err().message.contains("no valid port"));
}
