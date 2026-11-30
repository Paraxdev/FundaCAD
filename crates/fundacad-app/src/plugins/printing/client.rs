//! FundaCAD 1's printerClient.ts: the printer list and Moonraker's requests and replies, free of any transport. U1
//! firmware 1.3.0 trusts the LAN (no API key), keeps filament state in the `print_task_config` printer object, and
//! takes a job by POST /server/files/upload then POST /server/files/start_local_print with a `map_table` remap.

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::i18n::tr;

pub const REGISTRY: &str = "printers.json";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const STATUS_OBJECTS: &str = "print_stats&virtual_sdcard&display_status";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterKind {
    #[default]
    MoonrakerU1,
    Moonraker,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrinterConfig {
    pub id: String,
    pub name: String,
    /// A bare host or IP: no scheme, slash, '@' or whitespace.
    pub host: String,
    pub port: u16,
    pub kind: PrinterKind,
    /// The port of the printer's webcam HTTP server, the U1 ships it on 80.
    pub webcam_port: u16,
}

/// What a fresh install writes, so there is one printer to edit and never a real looking one. The id is "u1" because
/// that is the active printer until another is picked.
pub fn seed() -> Vec<PrinterConfig> {
    vec![PrinterConfig {
        id: "u1".into(),
        name: "Example printer, edit me".into(),
        host: "192.168.1.50".into(),
        port: 7125,
        kind: PrinterKind::MoonrakerU1,
        webcam_port: 80,
    }]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Unreachable,
    Busy,
    NozzleMismatch,
    Rejected,
    Protocol,
    Config,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrinterError {
    pub code: Code,
    pub message: String,
}

pub fn fail(code: Code, message: impl Into<String>) -> PrinterError {
    PrinterError { code, message: message.into() }
}

impl std::fmt::Display for PrinterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// What a person reads when a send fails, always with the reason the printer or the network gave.
pub fn send_failure(e: &PrinterError) -> String {
    let reason = e.message.as_str();
    match e.code {
        Code::Busy => tr!("printing.fail.busy", reason = reason),
        Code::NozzleMismatch => tr!("printing.fail.nozzle", reason = reason),
        Code::Unreachable => tr!("printing.fail.unreachable", reason = reason),
        Code::Config => tr!("printing.fail.config", reason = reason),
        Code::Protocol => tr!("printing.fail.protocol", reason = reason),
        Code::Rejected => tr!("printing.fail.rejected", reason = reason),
    }
}

/// What a person reads when the printer cannot be asked what it has loaded.
pub fn reach_failure(e: &PrinterError) -> String {
    match e.code {
        Code::Config => tr!("printing.fail.config", reason = &e.message),
        _ => tr!("printing.fail.reach", reason = &e.message),
    }
}

pub fn valid_host(host: &str) -> bool {
    !host.is_empty() && host.len() <= 253 && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// The plugin's own folder under the settings folder, FundaCAD 1's plugin-data/<id>.
pub fn data_dir(config: &Path) -> PathBuf {
    config.join("plugin-data").join(super::ID)
}

/// A stored list, tolerant of entries written before `webcam_port` existed, as FundaCAD 1 read it.
pub fn parse_registry(text: &str) -> Result<Vec<PrinterConfig>, PrinterError> {
    let raw: Value = serde_json::from_str(text).map_err(|e| fail(Code::Config, format!("{REGISTRY}: {e}")))?;
    let Value::Array(items) = raw else { return Err(fail(Code::Config, format!("{REGISTRY}: not a list"))) };
    let text_of = |p: &Value, k: &str| match p.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    };
    // A port that is not a whole number in range reads as 0, which every request refuses, rather than wrapping.
    let port_of = |p: &Value, k: &str, dflt: u16| match p.get(k) {
        None | Some(Value::Null) => dflt,
        Some(v) => v.as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(0),
    };
    Ok(items
        .iter()
        .map(|p| PrinterConfig {
            id: text_of(p, "id"),
            name: text_of(p, "name"),
            host: text_of(p, "host"),
            port: port_of(p, "port", 0),
            kind: if p.get("kind").and_then(Value::as_str) == Some("Moonraker") {
                PrinterKind::Moonraker
            } else {
                PrinterKind::MoonrakerU1
            },
            webcam_port: port_of(p, "webcam_port", 80),
        })
        .collect())
}

/// The list in `dir`, the example written first when there is none.
pub fn load(dir: &Path) -> Result<Vec<PrinterConfig>, PrinterError> {
    let path = dir.join(REGISTRY);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_registry(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let list = seed();
            save(dir, &list)?;
            Ok(list)
        }
        Err(e) => Err(fail(Code::Config, format!("{}: {e}", path.display()))),
    }
}

pub fn save(dir: &Path, list: &[PrinterConfig]) -> Result<(), PrinterError> {
    let io = |e: std::io::Error| fail(Code::Config, format!("{}: {e}", dir.join(REGISTRY).display()));
    std::fs::create_dir_all(dir).map_err(io)?;
    let text = serde_json::to_string_pretty(list).map_err(|e| fail(Code::Config, e.to_string()))?;
    let tmp = dir.join(format!("{REGISTRY}.tmp"));
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, dir.join(REGISTRY)).map_err(io)
}

/// Reads the list from disk, applies `change` and writes it back, so a list that failed to read is never overwritten.
pub fn edit(
    dir: &Path,
    change: impl FnOnce(&mut Vec<PrinterConfig>) -> Result<(), PrinterError>,
) -> Result<Vec<PrinterConfig>, PrinterError> {
    let mut list = load(dir)?;
    change(&mut list)?;
    save(dir, &list)?;
    Ok(list)
}

pub fn upsert(list: &mut Vec<PrinterConfig>, cfg: PrinterConfig) -> Result<(), PrinterError> {
    if cfg.id.trim().is_empty() {
        return Err(fail(Code::Config, "printer id required"));
    }
    if !valid_host(&cfg.host) {
        return Err(fail(Code::Config, format!("invalid host {:?} (bare IP/hostname only)", cfg.host)));
    }
    if cfg.port == 0 {
        return Err(fail(Code::Config, "the port must be between 1 and 65535"));
    }
    match list.iter_mut().find(|p| p.id == cfg.id) {
        Some(p) => *p = cfg,
        None => list.push(cfg),
    }
    Ok(())
}

/// An id no printer of `list` has yet.
pub fn fresh_id(list: &[PrinterConfig]) -> String {
    (1..).map(|n| format!("printer-{n}")).find(|id| !list.iter().any(|p| &p.id == id)).unwrap_or_default()
}

pub fn resolve<'a>(list: &'a [PrinterConfig], id: &str) -> Result<&'a PrinterConfig, PrinterError> {
    let cfg = list
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| fail(Code::Config, format!("no printer with id {id:?} in {REGISTRY}")))?;
    if !valid_host(&cfg.host) {
        return Err(fail(Code::Config, format!("invalid host {:?}", cfg.host)));
    }
    if cfg.port == 0 {
        return Err(fail(Code::Config, format!("printer {id:?} has no valid port in {REGISTRY}")));
    }
    Ok(cfg)
}

#[derive(Clone, Debug, PartialEq)]
pub enum PartValue {
    Text(String),
    File { filename: String, mime: String, bytes: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub value: PartValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Empty,
    Json(Value),
    Form(Vec<Part>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub host: String,
    pub port: u16,
    /// The path and query.
    pub path: String,
    pub body: Body,
    pub timeout: Duration,
}

impl Request {
    fn get(host: &str, port: u16, path: String) -> Self {
        Request { method: "GET", host: host.into(), port, path, body: Body::Empty, timeout: DEFAULT_TIMEOUT }
    }

    fn post(cfg: &PrinterConfig, path: String, body: Body) -> Self {
        Request { method: "POST", body, ..Request::get(&cfg.host, cfg.port, path) }
    }

    pub fn url(&self) -> String {
        format!("http://{}:{}{}", self.host, self.port, self.path)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartOpts {
    pub bed_level: bool,
    pub flow_calibrate: bool,
    pub time_lapse_camera: bool,
}

pub fn server_info(cfg: &PrinterConfig) -> Request {
    Request::get(&cfg.host, cfg.port, "/server/info".into())
}

pub fn objects_query(cfg: &PrinterConfig, objects: &str) -> Request {
    Request::get(&cfg.host, cfg.port, format!("/printer/objects/query?{objects}"))
}

pub fn status_query(cfg: &PrinterConfig) -> Request {
    objects_query(cfg, STATUS_OBJECTS)
}

pub fn filaments_query(cfg: &PrinterConfig) -> Request {
    objects_query(cfg, "print_task_config")
}

pub fn snapshot(cfg: &PrinterConfig) -> Request {
    Request::get(&cfg.host, cfg.webcam_port, "/webcam/snapshot.jpg".into())
}

/// Upload with print=false, then start separately so the map_table can go along.
pub fn upload(cfg: &PrinterConfig, remote: &str, bytes: Vec<u8>) -> Request {
    let parts = vec![
        Part { name: "print".into(), value: PartValue::Text("false".into()) },
        Part {
            name: "file".into(),
            value: PartValue::File { filename: remote.into(), mime: "application/octet-stream".into(), bytes },
        },
    ];
    Request { timeout: UPLOAD_TIMEOUT, ..Request::post(cfg, "/server/files/upload".into(), Body::Form(parts)) }
}

pub fn start_local_print(cfg: &PrinterConfig, remote: &str, map_table: &[(usize, usize)], o: StartOpts) -> Request {
    let flag = |b: bool| if b { 1 } else { 0 };
    let value = json!({
        "path": remote,
        "options": {
            "map_table": map_table_string(map_table),
            "bed_level": flag(o.bed_level),
            "flow_calibrate": flag(o.flow_calibrate),
            "time_lapse_camera": flag(o.time_lapse_camera),
        },
    });
    Request::post(cfg, "/server/files/start_local_print".into(), Body::Json(value))
}

/// A plain Moonraker machine only knows printer/print/start.
pub fn print_start(cfg: &PrinterConfig, remote: &str) -> Request {
    Request::post(cfg, format!("/printer/print/start?filename={}", encode_component(remote)), Body::Empty)
}

/// encodeURIComponent.
pub fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The filament remap as the string the U1 firmware parses, `[[logical,physical],...]`, itself nested as a JSON string
/// inside the start_local_print body.
pub fn map_table_string(map_table: &[(usize, usize)]) -> String {
    let pairs: Vec<[usize; 2]> = map_table.iter().map(|&(l, p)| [l, p]).collect();
    serde_json::to_string(&pairs).unwrap_or_default()
}

/// A bare filename on the printer's gcodes root.
pub fn remote_file_name(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect();
    if safe.ends_with(".gcode") {
        safe
    } else {
        format!("{safe}.gcode")
    }
}

/// multipart/form-data, as the browser's FormData sent it.
pub fn form_body(parts: &[Part], boundary: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for p in parts {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match &p.value {
            PartValue::Text(text) => {
                out.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{}\"\r\n\r\n", p.name).as_bytes(),
                );
                out.extend_from_slice(text.as_bytes());
            }
            PartValue::File { filename, mime, bytes } => {
                out.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{}\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n",
                        p.name
                    )
                    .as_bytes(),
                );
                out.extend_from_slice(bytes);
            }
        }
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// The reply of a call that must succeed, as `what` failed with the status and what the printer said.
pub fn require_ok(r: &Response, code: Code, what: &str) -> Result<(), PrinterError> {
    if r.ok() {
        return Ok(());
    }
    let said = r.text();
    let said = said.trim();
    let said: String = said.chars().take(300).collect();
    Err(fail(
        code,
        if said.is_empty() {
            format!("{what}: HTTP {}", r.status)
        } else {
            format!("{what}: HTTP {}, {said}", r.status)
        },
    ))
}

pub fn json_of(r: &Response) -> Result<Map<String, Value>, PrinterError> {
    match serde_json::from_slice::<Value>(&r.body) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Ok(Map::new()),
        Err(e) => Err(fail(Code::Protocol, format!("the reply is not JSON: {e}"))),
    }
}

fn obj<'a>(v: Option<&'a Value>) -> &'a Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    v.and_then(Value::as_object).unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

fn text(v: Option<&Value>, dflt: &str) -> String {
    v.and_then(Value::as_str).unwrap_or(dflt).to_owned()
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.)
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeInfo {
    pub online: bool,
    pub klippy_state: String,
    pub moonraker_version: String,
}

pub fn parse_probe(v: &Map<String, Value>) -> ProbeInfo {
    let res = obj(v.get("result"));
    ProbeInfo {
        online: res.get("klippy_connected") == Some(&Value::Bool(true)),
        klippy_state: text(res.get("klippy_state"), ""),
        moonraker_version: text(res.get("moonraker_version"), ""),
    }
}

fn result_status(v: &Map<String, Value>) -> &Map<String, Value> {
    obj(obj(v.get("result")).get("status"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintStatus {
    /// printing, paused, complete, standby, error and so on.
    pub state: String,
    pub filename: String,
    /// 0 to 1.
    pub progress: f64,
    pub print_duration: f64,
    pub total_duration: f64,
}

impl PrintStatus {
    pub fn running(&self) -> bool {
        self.state == "printing" || self.state == "paused"
    }
}

pub fn parse_status(v: &Map<String, Value>) -> PrintStatus {
    let status = result_status(v);
    let ps = obj(status.get("print_stats"));
    let vs = obj(status.get("virtual_sdcard"));
    PrintStatus {
        state: text(ps.get("state"), "unknown"),
        filename: text(ps.get("filename"), ""),
        progress: num(vs.get("progress")),
        print_duration: num(ps.get("print_duration")),
        total_duration: num(ps.get("total_duration")),
    }
}

/// The pill's text while a job runs, None once it has stopped.
pub fn status_line(s: &PrintStatus) -> Option<String> {
    let percent = format!("{}", (s.progress * 100.).round() as i64);
    match s.state.as_str() {
        "printing" => Some(tr!("printing.status.printing", file = &s.filename, percent = &percent)),
        "paused" => Some(tr!("printing.status.paused", file = &s.filename, percent = &percent)),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolheadFilament {
    pub index: usize,
    pub vendor: String,
    pub material: String,
    pub sub_type: String,
    /// "#RRGGBB".
    pub color: String,
    pub present: bool,
}

/// print_task_config gives "RRGGBBAA", RGB is taken, and a neutral grey when it is not a colour.
pub fn argb_to_hex(color: &str) -> String {
    let s = color.trim_start_matches('#');
    if s.len() >= 6 && s.as_bytes()[..6].iter().all(u8::is_ascii_hexdigit) {
        format!("#{}", s[..6].to_ascii_uppercase())
    } else {
        "#808080".into()
    }
}

pub fn parse_filaments(v: &Map<String, Value>) -> Result<Vec<ToolheadFilament>, PrinterError> {
    let ptc = obj(result_status(v).get("print_task_config"));
    let arr = |k: &str| ptc.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (vendors, types, subs, colors, exists) = (
        arr("filament_vendor"),
        arr("filament_type"),
        arr("filament_sub_type"),
        arr("filament_color_rgba"),
        arr("filament_exist"),
    );
    let n = types.len().max(colors.len());
    if n == 0 {
        return Err(fail(Code::Protocol, "printer returned no filament slots (print_task_config empty)"));
    }
    Ok((0..n)
        .map(|i| ToolheadFilament {
            index: i,
            vendor: text(vendors.get(i), ""),
            material: text(types.get(i), ""),
            sub_type: text(subs.get(i), ""),
            color: argb_to_hex(&text(colors.get(i), "")),
            present: exists.get(i) == Some(&Value::Bool(true)),
        })
        .collect())
}

/// start_local_print answers `{state: success|error|busy, message}`, mapped so a busy printer reads apart from a
/// nozzle mismatch.
pub fn interpret_start_reply(v: &Map<String, Value>) -> Option<PrinterError> {
    let state = text(v.get("state"), "");
    let msg = text(v.get("message"), "");
    if state == "success" {
        return None;
    }
    if state == "busy" {
        return Some(fail(Code::Busy, if msg.is_empty() { "printer is busy".into() } else { msg }));
    }
    let low = msg.to_lowercase();
    let code = if low.contains("busy") || low.contains("printing") || low.contains("not ready") {
        Code::Busy
    } else if low.contains("nozzle") {
        Code::NozzleMismatch
    } else {
        Code::Rejected
    };
    Some(fail(code, if msg.is_empty() { "printer rejected the job".into() } else { msg }))
}

/// The bytes of a camera snapshot, or why the reply is not one. Only an HTML or JSON page is called not an image, a
/// camera that labels its JPEG oddly still gets decoded.
pub fn image_of(r: &Response) -> Result<&[u8], String> {
    if !r.ok() {
        return Err(format!("HTTP {}", r.status));
    }
    if r.body.is_empty() {
        return Err("reply was empty".into());
    }
    let ct = r.content_type.as_deref().unwrap_or("").to_ascii_lowercase();
    let mime = ct.split(';').next().unwrap_or("").trim();
    let page = matches!(mime, "text/html" | "application/xhtml+xml" | "application/json" | "text/json")
        || mime.ends_with("+json");
    if page {
        return Err(format!("reply was not an image ({mime})"));
    }
    Ok(&r.body)
}

/// One slot a job prints, a logical gcode tool Tn.
#[derive(Clone, Debug, PartialEq)]
pub struct LogicalSlot {
    pub index: usize,
    pub name: String,
    pub color: String,
    pub material: Option<String>,
}

fn rgb(hex: &str) -> [i64; 3] {
    let s = hex.trim_start_matches('#');
    let c = |i: usize| s.get(i..i + 2).and_then(|h| i64::from_str_radix(h, 16).ok()).unwrap_or(0);
    [c(0), c(2), c(4)]
}

fn color_dist(a: &str, b: &str) -> i64 {
    let (a, b) = (rgb(a), rgb(b));
    (0..3).map(|i| (a[i] - b[i]).pow(2)).sum()
}

/// printDialog.ts autoMatch: a present toolhead with the same material, ties and material free palettes by nearest
/// colour.
pub fn auto_match(slot: &LogicalSlot, toolheads: &[ToolheadFilament]) -> usize {
    let present: Vec<&ToolheadFilament> = toolheads.iter().filter(|t| t.present).collect();
    let pool: Vec<&ToolheadFilament> = if present.is_empty() { toolheads.iter().collect() } else { present };
    let mut best = pool.first().map_or(slot.index, |t| t.index);
    let mut best_score = i64::MAX;
    for t in pool {
        let miss = match &slot.material {
            Some(m) if !m.is_empty() && !t.material.is_empty() && !m.eq_ignore_ascii_case(&t.material) => 1_000_000_000,
            _ => 0,
        };
        let score = miss + color_dist(&slot.color, &t.color);
        if score < best_score {
            (best_score, best) = (score, t.index);
        }
    }
    best
}

/// "3: Polymaker PLA", "2: Toolhead 2 (empty)".
pub fn toolhead_label(t: &ToolheadFilament) -> String {
    let joined = format!("{} {}", t.vendor, t.material);
    let name = match joined.trim() {
        "" => tr!("printing.send.toolhead", n = &(t.index + 1).to_string()),
        s => s.to_owned(),
    };
    if t.present {
        format!("{}: {name}", t.index + 1)
    } else {
        tr!("printing.send.toolheadEmpty", n = &(t.index + 1).to_string(), name = &name)
    }
}
