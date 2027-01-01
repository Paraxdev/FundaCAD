//! The window's live engine: a `fundacad-engine --ws` of its own on a loopback port only the token opens, which
//! fundacad-mcp dials as it dialled FundaCAD 1's. A thread hosts the open document on it over the same socket.

use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use fundacad_client::WorkerCommand;
use serde_json::{json, Map, Value};
use tungstenite::{Message, WebSocket};

use super::session_file;

pub const POLL: Duration = Duration::from_millis(200);
const START_TIMEOUT: Duration = Duration::from_secs(60);
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const RELEASE_TIMEOUT: Duration = Duration::from_millis(300);
/// The id every host request goes out under, one at a time on this socket.
const HOST_ID: &str = "host";

/// What the UI and the host thread share.
#[derive(Default)]
pub struct Shared {
    /// The document to host, None to stop hosting.
    pub request: Mutex<Option<super::Publish>>,
    pub proposals: Mutex<Vec<Map<String, Value>>>,
    pub guests: Mutex<Vec<String>>,
    pub guide: Mutex<Guide>,
}

/// The guide an assistant shows, on its way between the engine and the window.
#[derive(Default)]
pub struct Guide {
    pub state: Value,
    pub commands: Vec<Value>,
}

pub struct Host {
    child: Child,
    #[cfg(windows)]
    _job: Option<fundacad_engine::sandbox::Job>,
    token: String,
    file: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Host {
    /// Starts the engine, writes the session file unless `gate` moved past `generation`, and begins hosting what
    /// `shared` holds.
    pub fn start(
        engine: WorkerCommand,
        file: PathBuf,
        shared: Arc<Shared>,
        gate: &Mutex<u64>,
        generation: u64,
    ) -> Result<Host, String> {
        let token = session_file::mint_token()?;
        let mut cmd = Command::new(&engine.exe);
        cmd.args(&engine.args)
            .arg("--ws")
            .env("FUNDACAD_ENGINE_PORT", "0")
            .env("FUNDACAD_ENGINE_TOKEN", &token)
            // Held open by `child`: an app that is killed takes its engine along.
            .env(fundacad_client::OWNER_ENV, fundacad_client::OWNER_STDIN)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in &engine.env {
            cmd.env(k, v);
        }
        #[cfg(windows)]
        let (mut child, job) = {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let (child, job) =
                fundacad_engine::sandbox::Job::spawn(&mut cmd, CREATE_NO_WINDOW).map_err(|e| e.to_string())?;
            let job = job.map_err(|e| log::warn!("the live engine runs outside a job object: {e}")).ok();
            (child, job)
        };
        #[cfg(not(windows))]
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let port = match listening(&mut child) {
            Ok(p) => p,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        let mut host = Host {
            child,
            #[cfg(windows)]
            _job: job,
            token: token.clone(),
            file,
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        };
        {
            let gate = gate.lock().unwrap_or_else(|p| p.into_inner());
            if *gate != generation {
                return Err("sharing stopped while the live engine started".into());
            }
            session_file::write(&host.file, port, &token)?;
        }
        let stop = host.stop.clone();
        let thread = std::thread::Builder::new()
            .name("live-host".into())
            .spawn(move || serve(port, &token, &shared, &stop))
            .map_err(|e| e.to_string())?;
        host.thread = Some(thread);
        Ok(host)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Killed first, so a host thread waiting on a reply fails at once instead of after REPLY_TIMEOUT.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        session_file::remove(&self.file, &self.token);
    }
}

impl Host {
    /// How the engine ended, None while it runs.
    pub fn exited(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }
}

/// The port from the engine's `LISTENING <port>` line, read on a thread so a silent engine cannot hang the caller.
fn listening(child: &mut Child) -> Result<u16, String> {
    let out = child.stdout.take().ok_or("the live engine has no stdout")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(port) = line.strip_prefix("LISTENING ").and_then(|p| p.trim().parse::<u16>().ok()) {
                let _ = tx.send(port);
            }
        }
    });
    rx.recv_timeout(START_TIMEOUT).map_err(|_| "the live engine did not start".to_string())
}

type Socket = WebSocket<TcpStream>;

fn connect(port: u16, token: &str) -> Option<Socket> {
    let stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(REPLY_TIMEOUT)).ok()?;
    let (ws, _) = tungstenite::client(session_file::socket_url(port, token), stream).ok()?;
    Some(ws)
}

fn call(ws: &mut Socket, text: &str) -> Option<Value> {
    ws.send(Message::text(text)).ok()?;
    loop {
        let Message::Text(reply) = ws.read().ok()? else { continue };
        let Ok(v) = serde_json::from_str::<Value>(reply.as_str()) else { continue };
        if v.get("id").and_then(Value::as_str) == Some(HOST_ID) {
            return Some(v);
        }
    }
}

/// Tells the engine what the guide shows and takes the steps sent since. False once the socket is gone.
fn guide(sock: &mut Socket, shared: &Shared) -> bool {
    let state = shared.guide.lock().unwrap_or_else(|p| p.into_inner()).state.clone();
    let text = json!({"id": HOST_ID, "op": "session_guide", "state": state}).to_string();
    let Some(mut reply) = call(sock, &text) else { return false };
    // An engine without the op answers with an error, which leaves the guide out and hosting as it is.
    if let Some(Value::Array(sent)) = reply.pointer_mut("/result/commands").map(Value::take) {
        shared.guide.lock().unwrap_or_else(|p| p.into_inner()).commands.extend(sent);
    }
    true
}

fn serve(port: u16, token: &str, shared: &Shared, stop: &AtomicBool) {
    let release = json!({"id": HOST_ID, "op": "session_release"}).to_string();
    let mut ws: Option<Socket> = None;
    let mut hosted = false;
    // The copy the engine holds on this connection, so an unchanged document is not sent again.
    let mut held: Option<u64> = None;
    while !stop.load(Ordering::Relaxed) {
        if ws.is_none() {
            ws = connect(port, token);
            hosted = false;
            held = None;
        }
        if let Some(sock) = ws.as_mut() {
            let request = shared.request.lock().unwrap_or_else(|p| p.into_inner()).clone();
            let reply = match &request {
                Some(p) if held == Some(p.copy) => call(sock, &p.beat),
                Some(p) => {
                    if let Some(b) = &p.blobs {
                        crate::files::hand_out(&b.doc, &b.from, &b.to, stop);
                    }
                    call(sock, &p.full)
                }
                None if hosted => call(sock, &release),
                None => Some(Value::Null),
            };
            match reply {
                None => ws = None,
                Some(v) => {
                    hosted = request.is_some();
                    held = request.as_ref().map(|p| p.copy);
                    let result = v.get("result");
                    let guests: Vec<String> = result
                        .and_then(|r| r.get("guests"))
                        .and_then(Value::as_array)
                        .map(|g| g.iter().filter_map(Value::as_str).map(str::to_string).collect())
                        .unwrap_or_default();
                    let taken = result.and_then(|r| r.get("proposals")).and_then(Value::as_array);
                    let taken: Vec<_> = taken.into_iter().flatten().filter_map(Value::as_object).cloned().collect();
                    *shared.guests.lock().unwrap_or_else(|p| p.into_inner()) = guests;
                    shared.proposals.lock().unwrap_or_else(|p| p.into_inner()).extend(taken);
                    if hosted && !guide(sock, shared) {
                        ws = None;
                    }
                }
            }
        }
        std::thread::sleep(POLL);
    }
    if let (Some(sock), true) = (ws.as_mut(), hosted) {
        let _ = sock.get_ref().set_read_timeout(Some(RELEASE_TIMEOUT));
        let _ = call(sock, &release);
        let _ = sock.close(None);
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
