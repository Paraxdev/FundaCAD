//! One FundaCAD 2 per person, as FundaCAD 1's single instance plugin kept it: a later launch hands its files to the
//! running app, which opens them and comes to the front, and the later process ends. Windows talks over a named pipe
//! whose first instance the running app owns, Linux and macOS over a unix socket beside a lock file the running app
//! holds, so a socket a crash left behind is replaced. A running app that does not answer in time is left alone and the
//! launch opens its own window.
//!
//! CLI modes (any `--` argument), shot and test runs and safe mode never take part. FUNDA_INSTANCE_KEY=<name> makes a
//! test run take part anyway, under its own name.

#[cfg(test)]
#[path = "instance_tests.rs"]
mod tests;

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const KEY_ENV: &str = "FUNDA_INSTANCE_KEY";
/// Set by test and shot runs, which keep to themselves.
const ISOLATED_ENVS: [&str; 4] = ["FUNDA_SHOT", "FUNDA_SHOT_RUN", "FUNDA_KIT", crate::settings::DIR_ENV];
const MAGIC: &str = "fundacad2-launch";
const MAX_REQUEST: u64 = 1 << 20;

#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// How long a launch keeps trying to reach a running app that is starting or busy accepting another.
    pub connect: Duration,
    /// How long the running app's window has to take a request.
    pub ack: Duration,
    /// How long a launch waits for the answer once it is connected, a little past `ack`.
    pub reply: Duration,
}

pub const WAITS: Waits = Waits {
    connect: Duration::from_millis(1500),
    ack: Duration::from_millis(3000),
    reply: Duration::from_millis(4500),
};

pub enum Claim {
    /// This is the running app now, later launches reach it here.
    Primary(Server),
    /// The running app took the files, this process ends.
    Forwarded,
    /// This launch keeps to itself.
    Alone,
}

/// Whether a launch with `args` (argv[0] first) takes part.
pub fn takes_part(args: &[OsString], env: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    if args.iter().skip(1).any(|a| a.to_string_lossy().starts_with("--")) {
        return false;
    }
    if crate::safe_mode::env_on(env(crate::safe_mode::ENV).as_deref().and_then(|v| v.to_str())) {
        return false;
    }
    set(KEY_ENV) || !ISOLATED_ENVS.iter().any(|k| set(k))
}

/// The files a launch names, absolute against `cwd`. None when one is not UTF-8, which the request cannot carry.
pub fn launch_paths(args: &[OsString], cwd: &Path) -> Option<Vec<String>> {
    args.iter()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| cwd.join(a).into_os_string().into_string().ok())
        .collect()
}

pub fn encode(paths: &[String]) -> Vec<u8> {
    let mut line = serde_json::json!({ "magic": MAGIC, "paths": paths }).to_string().into_bytes();
    line.push(b'\n');
    line
}

pub fn decode(line: &[u8]) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_slice(line).ok()?;
    if v.get("magic")?.as_str()? != MAGIC {
        return None;
    }
    v.get("paths")?.as_array()?.iter().map(|p| p.as_str().map(str::to_owned)).collect()
}

/// The name both sides meet under: the person's own config folder, so each person and each portable copy has its own.
fn key_source(env: impl Fn(&str) -> Option<OsString>) -> String {
    match env(KEY_ENV).filter(|v| !v.is_empty()) {
        Some(k) => format!("key:{}", k.to_string_lossy()),
        None => {
            let dir = crate::settings::config_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            format!("dir:{}", if cfg!(windows) { dir.to_lowercase() } else { dir })
        }
    }
}

pub fn key_of(source: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(source.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// This launch: Forwarded when the running app took its files, else whether it runs the listener.
pub fn claim_launch() -> Claim {
    let args: Vec<OsString> = std::env::args_os().collect();
    let env = |k: &str| std::env::var_os(k);
    if !takes_part(&args, env) {
        return Claim::Alone;
    }
    let Some(paths) = std::env::current_dir().ok().and_then(|cwd| launch_paths(&args, &cwd)) else {
        return Claim::Alone;
    };
    let Some(endpoint) = Endpoint::for_key(&key_of(&key_source(env))) else { return Claim::Alone };
    claim(&endpoint, &paths, WAITS)
}

enum Sent {
    Taken,
    /// Nothing listens yet, or the one listening is busy with another launch.
    NoListener,
    /// The running app did not take the files in time, or said no.
    Refused,
}

pub fn claim(endpoint: &Endpoint, paths: &[String], waits: Waits) -> Claim {
    let until = Instant::now() + waits.connect;
    loop {
        match endpoint.listen() {
            Ok(Some(server)) => return Claim::Primary(server),
            Ok(None) => {}
            Err(e) => {
                log::warn!("single instance: cannot listen, {e}");
                return Claim::Alone;
            }
        }
        match send(endpoint, paths, waits) {
            Sent::Taken => return Claim::Forwarded,
            Sent::Refused => return Claim::Alone,
            Sent::NoListener if Instant::now() >= until => return Claim::Alone,
            Sent::NoListener => std::thread::sleep(Duration::from_millis(40)),
        }
    }
}

/// Sends the request on a thread of its own, so a running app that hangs mid answer cannot hang this launch.
fn send(endpoint: &Endpoint, paths: &[String], waits: Waits) -> Sent {
    let Some(stream) = endpoint.connect() else { return Sent::NoListener };
    let request = encode(paths);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut stream = stream;
        let answer = stream.write_all(&request).and_then(|()| stream.flush()).ok().and_then(|()| {
            let mut line = String::new();
            BufReader::new(stream.take(16)).read_line(&mut line).ok()?;
            Some(line.trim() == "ok")
        });
        let _ = tx.send(answer == Some(true));
    });
    match rx.recv_timeout(waits.reply) {
        Ok(true) => Sent::Taken,
        _ => Sent::Refused,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Waiting,
    Taken,
    Dropped,
}

type Shared = Arc<(Mutex<State>, Condvar)>;

/// A later launch's files, for the window to take. Dropped untaken, the launch is told no and opens its own window.
pub struct Request {
    pub paths: Vec<PathBuf>,
    state: Shared,
}

impl Request {
    /// The files, unless the launch gave up waiting and opened its own window already.
    pub fn take(mut self) -> Option<Vec<PathBuf>> {
        settle(&self.state, State::Taken).then(|| std::mem::take(&mut self.paths))
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        settle(&self.state, State::Dropped);
    }
}

/// Moves a waiting request on to `to`, true when it was still waiting.
fn settle(state: &Shared, to: State) -> bool {
    let (lock, ready) = &**state;
    let mut s = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if *s != State::Waiting {
        return false;
    }
    *s = to;
    ready.notify_all();
    true
}

/// Reads one request off `stream`, hands it to the window and answers whether it was taken within `ack`.
pub fn answer(stream: impl Read + Write, to: &async_channel::Sender<Request>, ack: Duration) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let read = (&mut reader).take(MAX_REQUEST).read_until(b'\n', &mut line);
    let taken = match read.ok().and_then(|_| decode(&line)) {
        Some(paths) => {
            let state: Shared = Arc::new((Mutex::new(State::Waiting), Condvar::new()));
            let request = Request { paths: paths.into_iter().map(PathBuf::from).collect(), state: state.clone() };
            to.send_blocking(request).is_ok() && {
                let (lock, ready) = &*state;
                let s = lock.lock().unwrap_or_else(PoisonError::into_inner);
                let (mut s, _) =
                    ready.wait_timeout_while(s, ack, |s| *s == State::Waiting).unwrap_or_else(PoisonError::into_inner);
                if *s == State::Waiting {
                    *s = State::Dropped;
                }
                *s == State::Taken
            }
        }
        None => false,
    };
    let mut stream = reader.into_inner();
    let _ = stream.write_all(if taken { b"ok\n" } else { b"no\n" }).and_then(|()| stream.flush());
}

/// The running app's listener, before it serves.
pub struct Server {
    listener: platform::Listener,
}

impl Server {
    /// Answers later launches on a thread of its own from now on, their requests come out of the channel.
    pub fn serve(self, ack: Duration) -> async_channel::Receiver<Request> {
        let (tx, rx) = async_channel::unbounded();
        let listener = self.listener;
        std::thread::Builder::new()
            .name("single-instance".into())
            .spawn(move || listener.run(&tx, ack))
            .expect("start the single instance listener");
        rx
    }
}

pub use platform::Endpoint;

/// Brings the window up from the taskbar and to the front, unless it is a shot run's.
pub fn to_front(window: &mut gpui::Window) {
    #[cfg(feature = "shot")]
    if crate::shot::active() {
        return;
    }
    platform::to_front(window);
}

#[cfg(windows)]
mod platform {
    use std::fs::File;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::Duration;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_PIPE_CONNECTED, HANDLE, HWND};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    use super::{answer, Request, Server};

    pub struct Endpoint {
        name: String,
    }

    impl Endpoint {
        pub fn for_key(key: &str) -> Option<Self> {
            Some(Self { name: format!(r"\\.\pipe\fundacad2-{key}") })
        }

        fn wide(&self) -> Vec<u16> {
            self.name.encode_utf16().chain([0]).collect()
        }

        /// Ok(None) when another process owns the name.
        pub fn listen(&self) -> std::io::Result<Option<Server>> {
            match create(&self.wide(), true) {
                Ok(first) => Ok(Some(Server { listener: Listener { first, name: self.wide() } })),
                Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) => Ok(None),
                Err(e) => Err(e),
            }
        }

        pub fn connect(&self) -> Option<File> {
            let pipe = std::fs::OpenOptions::new().read(true).write(true).open(&self.name).ok()?;
            // The launch was started by the person, so it may hand the right to come to the front to the running app.
            let mut pid = 0u32;
            unsafe {
                if GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid).is_ok() {
                    let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
                }
            }
            Some(pipe)
        }
    }

    fn create(name: &[u16], first: bool) -> std::io::Result<OwnedHandle> {
        let mut mode = PIPE_ACCESS_DUPLEX;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let pipe = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let h = unsafe {
            CreateNamedPipeW(PCWSTR(name.as_ptr()), mode, pipe, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, None)
        };
        if h.is_invalid() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(unsafe { OwnedHandle::from_raw_handle(h.0) })
    }

    pub struct Listener {
        first: OwnedHandle,
        name: Vec<u16>,
    }

    impl Listener {
        /// The next instance is made before the connected one closes, so the name never goes free while this runs.
        pub fn run(self, to: &async_channel::Sender<Request>, ack: Duration) {
            let mut waiting = self.first;
            loop {
                let connected = unsafe { ConnectNamedPipe(HANDLE(waiting.as_raw_handle()), None) };
                let ok = match connected {
                    Ok(()) => true,
                    Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                };
                let Ok(next) = create(&self.name, false) else {
                    log::warn!("single instance: the pipe cannot take more launches");
                    return;
                };
                if ok {
                    answer(File::from(waiting), to, ack);
                }
                waiting = next;
            }
        }
    }

    pub fn to_front(window: &mut gpui::Window) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::Win32(w) = handle.as_raw() else { return };
        let hwnd = HWND(w.hwnd.get() as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(unix)]
mod platform {
    use std::fs::File;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{answer, Request, Server};

    pub struct Endpoint {
        socket: PathBuf,
        lock: PathBuf,
    }

    /// A folder only this person can reach: the session's runtime folder, else one of their own in the temp folder.
    fn own_dir() -> Option<PathBuf> {
        if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()) {
            return Some(d);
        }
        let uid = unsafe { libc::getuid() };
        let dir = std::env::temp_dir().join(format!("fundacad2-{uid}"));
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
        let meta = std::fs::symlink_metadata(&dir).ok()?;
        (meta.is_dir() && meta.uid() == uid && meta.permissions().mode() & 0o077 == 0).then_some(dir)
    }

    impl Endpoint {
        pub fn for_key(key: &str) -> Option<Self> {
            Self::in_dir(&own_dir()?, key)
        }

        pub fn in_dir(dir: &Path, key: &str) -> Option<Self> {
            Some(Self {
                socket: dir.join(format!("fundacad2-{key}.sock")),
                lock: dir.join(format!("fundacad2-{key}.lock")),
            })
        }

        /// Ok(None) when a running app holds the lock. A socket file without it is a crashed app's, and goes.
        pub fn listen(&self) -> std::io::Result<Option<Server>> {
            let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&self.lock)?;
            match lock.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
                Err(std::fs::TryLockError::Error(e)) => return Err(e),
            }
            let _ = std::fs::remove_file(&self.socket);
            let socket = UnixListener::bind(&self.socket)?;
            Ok(Some(Server { listener: Listener { socket, _lock: lock } }))
        }

        pub fn connect(&self) -> Option<UnixStream> {
            UnixStream::connect(&self.socket).ok()
        }
    }

    pub struct Listener {
        socket: UnixListener,
        _lock: File,
    }

    impl Listener {
        pub fn run(self, to: &async_channel::Sender<Request>, ack: Duration) {
            for stream in self.socket.incoming() {
                let Ok(stream) = stream else { continue };
                // A launch that connects and never writes cannot keep the next one waiting.
                let _ = stream.set_read_timeout(Some(ack));
                answer(stream, to, ack);
            }
        }
    }

    pub fn to_front(window: &mut gpui::Window) {
        window.activate_window();
    }
}
