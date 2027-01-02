//! What the integration suites share: a fake engine on a real socket, so the link, framing and reply matching
//! are under test too, and the MCP server driven over its real stdio protocol.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Map, Value};
use tokio_tungstenite::tungstenite::Message;

pub fn free_port() -> u16 {
    let l = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback port");
    l.local_addr().expect("bound").port()
}

/// The op, its payload, and what the file the payload named held AT THE TIME:
/// an inline import's temporary file is deleted by the time the tool returns.
#[derive(Debug, Clone)]
pub struct Call {
    pub op: String,
    pub payload: Map<String, Value>,
    pub saw: Option<Vec<u8>>,
}

#[derive(Clone)]
pub struct FakeEngine {
    pub port: u16,
    pub token: String,
    pub calls: Arc<Mutex<Vec<Call>>>,
    /// Set to hang up on every connection without answering, which is what a
    /// window closing or an engine restarting looks like from the client.
    dead: Arc<std::sync::atomic::AtomicBool>,
}

impl FakeEngine {
    /// The handler gets the op and the payload and returns the reply body; `id` is filled in here.
    pub fn start(answer: impl Fn(&str, &Map<String, Value>) -> Value + Send + Sync + 'static) -> FakeEngine {
        // Bound here, before returning, so a client that connects straight
        // away never races the listener into existence.
        let std_listener = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback port");
        std_listener.set_nonblocking(true).expect("a nonblocking listener");
        let port = std_listener.local_addr().expect("bound").port();
        let engine = FakeEngine {
            port,
            token: "test-token".into(),
            calls: Arc::new(Mutex::new(Vec::new())),
            dead: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let answer = Arc::new(answer);
        let calls = engine.calls.clone();
        let dead = engine.dead.clone();
        tokio::spawn(async move {
            let listener = tokio::net::TcpListener::from_std(std_listener).expect("the listener joins the runtime");
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let answer = answer.clone();
                let calls = calls.clone();
                let dead = dead.clone();
                tokio::spawn(async move {
                    if dead.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
                        return;
                    };
                    while let Some(Ok(msg)) = ws.next().await {
                        let Message::Text(text) = msg else { continue };
                        if dead.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        let Ok(Value::Object(req)) = serde_json::from_str::<Value>(&text) else {
                            continue;
                        };
                        let op = req.get("op").and_then(Value::as_str).unwrap_or_default().to_string();
                        let saw =
                            req.get("path").and_then(Value::as_str).map(|p| std::fs::read(p).ok()).unwrap_or(None);
                        calls.lock().expect("no panics here").push(Call { op: op.clone(), payload: req.clone(), saw });
                        let mut reply = answer(&op, &req).as_object().cloned().unwrap_or_default();
                        reply.insert("id".into(), req.get("id").cloned().unwrap_or(Value::Null));
                        if ws.send(Message::Text(Value::Object(reply).to_string().into())).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        engine
    }

    /// An engine that answers every op with the same reply, which is what most
    /// of the import cases need.
    pub fn always(reply: Value) -> FakeEngine {
        FakeEngine::start(move |_op, _req| reply.clone())
    }

    /// Stop answering, the way a closed window does.
    pub fn die(&self) {
        self.dead.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().expect("no panics here").clone()
    }

    pub fn ops(&self) -> Vec<String> {
        self.calls().into_iter().map(|c| c.op).collect()
    }

    pub fn link(&self) -> fundacad_mcp::link::EngineLink {
        fundacad_mcp::link::EngineLink::attach(self.port, self.token.clone())
    }
}

/// What the real importer returns for a plain part: no colour, no assembly tree.
pub fn part_reply() -> Value {
    json!({"ok": true, "result": {"geom": "abc123", "solid": true, "faces": 15,
                                  "name": "bracket"}})
}

pub fn text_of(result: &rmcp::model::CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| match c {
            rmcp::model::ContentBlock::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

pub fn is_error(result: &rmcp::model::CallToolResult) -> bool {
    result.is_error.unwrap_or(false)
}

pub fn mcp_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_fundacad-mcp"))
}

/// `target/<profile>`, where the workspace's binaries and examples are. Taken from the server binary, since
/// cargo 1.100 runs test binaries from `build/<pkg>/<hash>/out`, no longer from `target/<profile>/deps`.
pub fn profile_dir() -> PathBuf {
    mcp_binary().parent().expect("target/<profile>").to_path_buf()
}

pub fn engine_binary() -> PathBuf {
    profile_dir().join(if cfg!(windows) { "fundacad-engine.exe" } else { "fundacad-engine" })
}

/// A session file nothing can find. NO TEST MAY FIND THE RUNNING APP: a server that attached would push every
/// change into the document on the user's screen, as one Python suite run did with six features.
pub fn no_app() -> PathBuf {
    std::env::temp_dir().join("fundacad-no-app-in-tests.json")
}

/// `fundacad-mcp` over its real stdio protocol, not its methods.
pub struct Mcp {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    next_id: i64,
    pub stderr: PathBuf,
}

impl Mcp {
    pub fn start(env: &BTreeMap<String, String>, cwd: &Path) -> Mcp {
        Mcp::start_with_args(env, cwd, &[])
    }

    pub fn start_with_args(env: &BTreeMap<String, String>, cwd: &Path, args: &[&str]) -> Mcp {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let stderr_path = std::env::temp_dir().join(format!(
            "fundacad-mcp-test-{}-{}.log",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let log = std::fs::File::create(&stderr_path).expect("a log file");
        let mut cmd = Command::new(mcp_binary());
        cmd.args(args).current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(log));
        cmd.env("FUNDACAD_SESSION_FILE", no_app());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("the MCP binary is built");
        let stdout = child.stdout.take().expect("piped");
        let mut mcp = Mcp { child, reader: BufReader::new(stdout), next_id: 0, stderr: stderr_path };
        mcp.rpc(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "1"}}),
        );
        mcp.notify("notifications/initialized");
        mcp
    }

    fn send(&mut self, line: &str) {
        let stdin = self.child.stdin.as_mut().expect("piped");
        writeln!(stdin, "{line}").expect("the server is alive");
        stdin.flush().expect("the server is alive");
    }

    pub fn notify(&mut self, method: &str) {
        self.send(&json!({"jsonrpc": "2.0", "method": method}).to_string());
    }

    pub fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string());
        loop {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line).expect("the server is alive");
            assert!(read > 0, "the server closed its stdout");
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if msg.get("id").and_then(Value::as_i64) == Some(id) {
                return msg;
            }
        }
    }

    /// One tool call, as {text, images, isError}.
    pub fn call(&mut self, name: &str, args: Value) -> ToolReply {
        let msg = self.rpc("tools/call", json!({"name": name, "arguments": args}));
        let result = msg.get("result").cloned().unwrap_or_else(|| json!({}));
        let mut text = String::new();
        let mut images: Vec<Vec<u8>> = Vec::new();
        for c in result.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            match c.get("type").and_then(Value::as_str) {
                Some("text") => text.push_str(c.get("text").and_then(Value::as_str).unwrap_or("")),
                Some("image") => {
                    use base64::Engine as _;
                    let data = c.get("data").and_then(Value::as_str).unwrap_or("");
                    images.push(base64::engine::general_purpose::STANDARD.decode(data).unwrap_or_default());
                }
                _ => {}
            }
        }
        ToolReply {
            text,
            images,
            is_error: result.get("isError").and_then(Value::as_bool).unwrap_or(false),
            error: msg.get("error").cloned(),
        }
    }

    pub fn tools(&mut self) -> Vec<Value> {
        self.rpc("tools/list", json!({}))["result"]["tools"].as_array().cloned().unwrap_or_default()
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(&self.stderr).unwrap_or_default()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Sends a tool call without waiting for its answer.
    pub fn ask(&mut self, name: &str, args: Value) {
        self.next_id += 1;
        let call = json!({"name": name, "arguments": args});
        self.send(&json!({"jsonrpc": "2.0", "id": self.next_id, "method": "tools/call", "params": call}).to_string());
    }

    /// Stops the last call sent, as a host does when its user presses stop.
    pub fn cancel(&mut self) {
        let params = json!({"requestId": self.next_id, "reason": "stopped"});
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": params}).to_string());
    }

    /// Closes the server's stdin, as a host that is leaving does.
    pub fn hang_up(&mut self) {
        self.child.stdin.take();
    }

    pub fn exited_within(&mut self, wait: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + wait;
        while matches!(self.child.try_wait(), Ok(None)) {
            if std::time::Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        true
    }

    /// TerminateProcess or SIGKILL, the way a host ends its servers.
    pub fn kill_hard(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.stderr);
    }
}

#[derive(Debug, Clone)]
pub struct ToolReply {
    pub text: String,
    pub images: Vec<Vec<u8>>,
    pub is_error: bool,
    pub error: Option<Value>,
}

pub fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
}

/// `fundacad-engine --ws` on its own port. The session file advertising it lives in a temp dir the server is
/// pointed at by env var, so no test writes into the real app data directory.
pub struct RealEngine {
    pub port: u16,
    pub token: String,
    pub session: PathBuf,
    dir: PathBuf,
    child: Child,
}

impl RealEngine {
    // free_port releases its port before the engine binds it, so a test starting beside this one can take it
    // first and the engine exits without listening; a fresh port is tried then.
    pub fn start() -> RealEngine {
        RealEngine::start_with_grace(0.0)
    }

    /// `grace` is how long the engine counts as still starting while no window has published; the other
    /// suites start it at 0 so a missing window answers at once.
    pub fn start_with_grace(grace: f64) -> RealEngine {
        RealEngine::start_with(&[("FUNDACAD_ENGINE_START_GRACE_S", &grace.to_string())])
    }

    pub fn start_with(env: &[(&str, &str)]) -> RealEngine {
        for _ in 0..5 {
            let port = free_port();
            let token = format!("live-test-{port}");
            let dir = std::env::temp_dir().join(format!("funda-live-e2e-{port}"));
            std::fs::create_dir_all(&dir).expect("a temp dir");
            let mut cmd = Command::new(engine_binary());
            cmd.arg("--ws")
                .env("FUNDACAD_ENGINE_PORT", port.to_string())
                .env("FUNDACAD_ENGINE_TOKEN", &token)
                .env("FUNDACAD_ENGINE_START_GRACE_S", "0")
                .envs(env.iter().copied())
                // The engine of a test binary that is killed, or never drops this, goes with it.
                .env(fundacad_protocol::OWNER_ENV, fundacad_protocol::OWNER_STDIN)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = cmd.spawn().expect("the engine binary is built");
            let stdout = child.stdout.take().expect("piped");
            let mut lines = BufReader::new(stdout).lines();
            let listening = lines.by_ref().take(200).any(|l| l.map(|l| l.starts_with("LISTENING")).unwrap_or(false));
            if !listening {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
            let session = dir.join("session.json");
            let engine = RealEngine { port, token, session, dir, child };
            engine.advertise();
            return engine;
        }
        panic!("the engine never said it was listening, on five ports");
    }

    pub fn advertise(&self) {
        std::fs::write(
            &self.session,
            json!({"port": self.port, "token": self.token,
                   "pid": self.child.id()})
            .to_string(),
        )
        .expect("a temp file");
    }

    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Closes the engine's stdin without stopping it, what is left of an owner that was killed.
    pub fn let_go(&mut self) {
        self.child.stdin.take();
    }

    /// Stop advertising, exactly as a closing app does.
    pub fn hide(&self) {
        let _ = std::fs::remove_file(&self.session);
    }

    /// No token, deliberately: an explicit token takes the override path
    /// and would skip the discovery these tests check.
    pub fn mcp_env(&self, mode: &str, advertised: bool) -> BTreeMap<String, String> {
        let session = if advertised { self.session.clone() } else { self.dir.join("nothing-here.json") };
        let mut env = BTreeMap::new();
        env.insert("FUNDACAD_MCP_MODE".into(), mode.into());
        env.insert("FUNDACAD_SESSION_FILE".into(), session.to_string_lossy().into_owned());
        env
    }

    pub async fn socket(&self) -> fundacad_mcp::link::Socket {
        fundacad_mcp::link::Socket::connect(self.port, &self.token).await.expect("the engine is listening")
    }
}

impl Drop for RealEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn a_document(n: usize, tag: &str) -> Value {
    json!({"version": 9, "parameters": {},
           "features": (0..n).map(|i| json!({"id": format!("f{i}"), "type": "box",
                                             "length": 10 + i, "width": 10, "height": 10,
                                             "name": tag}))
                             .collect::<Vec<Value>>()})
}

/// `src/live/liveSession.ts` in the fewest lines that keep its rules: publish and collect in one call, apply
/// through the document, raise the revision on every change, remember what was applied.
pub struct Host {
    pub socket: fundacad_mcp::link::Socket,
    pub rev: i64,
    pub doc: Value,
    pub applied: Vec<String>,
    pub can_edit: bool,
    /// An import is being read into the open document, so a whole other document is refused as the app does.
    pub importing: bool,
    pub refused: Vec<Value>,
    /// The document session it names, as the app does, or none like an older app.
    pub session: Option<String>,
    pub replacement: Option<String>,
    /// Opened right after the next proposal is applied, before the publish that acknowledges it.
    pub opens_after_apply: Option<String>,
    /// What the window shares as its title, the open file's path.
    pub title: String,
    /// File requests the engine handed over, which the app shows in its file chooser.
    pub asks: Vec<Value>,
    /// Every proposal it collected, whole, as the engine handed it over.
    pub proposals: Vec<Value>,
    next: u64,
}

impl Host {
    pub fn new(socket: fundacad_mcp::link::Socket) -> Host {
        Host {
            socket,
            rev: 1,
            doc: a_document(1, "from-the-app"),
            applied: Vec::new(),
            title: "part.funda".into(),
            can_edit: true,
            importing: false,
            refused: Vec::new(),
            session: None,
            replacement: None,
            opens_after_apply: None,
            asks: Vec::new(),
            proposals: Vec::new(),
            next: 0,
        }
    }

    pub async fn call(&mut self, op: &str, payload: Value) -> Value {
        self.next += 1;
        let id = format!("h{}", self.next);
        let mut req = payload.as_object().cloned().unwrap_or_default();
        req.insert("op".into(), json!(op));
        self.socket.request(&id, &Value::Object(req)).await.expect("the engine is listening")
    }

    pub async fn tick(&mut self) -> Value {
        let mut publish = json!({"document": self.doc, "revision": self.rev, "title": self.title,
                       "status": {"canEdit": self.can_edit, "applied": self.applied,
                                  "refused": self.refused, "building": false}});
        if let Some(session) = &self.session {
            publish["doc"] = json!(session);
            publish["status"]["replacement"] = json!(self.replacement);
        }
        let reply = self.call("session_host", publish).await;
        let res = reply.get("result").cloned().unwrap_or_else(|| json!({}));
        self.asks.extend(res.get("asks").and_then(Value::as_array).cloned().unwrap_or_default());
        for p in res.get("proposals").and_then(Value::as_array).cloned().unwrap_or_default() {
            self.proposals.push(p.clone());
            if !self.can_edit {
                continue;
            }
            if self.importing && p.get("replaces") == Some(&json!(true)) {
                let id = p.get("id").cloned().unwrap_or(Value::Null);
                self.refused.push(json!({"id": id, "message": "an import is still being read into the open document"}));
                continue;
            }
            if p.get("replaces") == Some(&json!(true)) {
                self.replacement = p["id"].as_str().map(str::to_owned);
            }
            self.doc = p.get("document").cloned().unwrap_or(Value::Null);
            self.rev += 1; // what loadDocument then onDocChange does in the app
            self.applied.push(p.get("id").and_then(Value::as_str).unwrap_or("").to_string());
            if self.applied.len() > 16 {
                self.applied.remove(0);
            }
            if let Some(next) = self.opens_after_apply.take() {
                self.session = Some(next);
                self.replacement = None;
                self.doc = a_document(1, "another-document");
                self.rev += 1;
            }
        }
        res
    }

    pub async fn pump(&mut self, seconds: f64) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
        while std::time::Instant::now() < end {
            self.tick().await;
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    pub fn feature_names(&self) -> Vec<String> {
        self.doc
            .get("features")
            .and_then(Value::as_array)
            .map(|fs| fs.iter().map(|f| f.get("name").and_then(Value::as_str).unwrap_or("").to_string()).collect())
            .unwrap_or_default()
    }
}
