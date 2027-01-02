//! One engine worker: a process spawned with piped stdio, its frames and its exit forwarded to the driver. Where an app
//! may start no process, an engine in this one (`in_process.rs`).

use crate::Input;
use fundacad_protocol::stdio::MAX_PAYLOAD;
use fundacad_protocol::{read_message, write_message, Message};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::in_process::{InProcess, StartEngine};

const STDERR_KEEP: usize = 40;

/// How to start a worker: the engine binary, `--stdio` by default, and its environment.
#[derive(Debug, Clone)]
pub struct WorkerCommand {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    /// The worker's own temp folder. Given, the worker runs sandboxed with it as its only writable place; None runs it
    /// with the user's full rights.
    pub temp: Option<PathBuf>,
    /// Starts the engine in this process instead of `exe`.
    pub(crate) here: Option<StartEngine>,
}

impl WorkerCommand {
    pub fn new(exe: impl Into<PathBuf>) -> WorkerCommand {
        WorkerCommand { exe: exe.into(), args: vec!["--stdio".into()], env: Vec::new(), temp: None, here: None }
    }

    /// An engine in this process. Its environment is this process's own, so every worker must be given the same.
    pub fn in_process(start: StartEngine) -> WorkerCommand {
        WorkerCommand { here: Some(start), ..WorkerCommand::new("") }
    }

    /// `FUNDACAD_ENGINE_EXE` when set, else `fundacad-engine` beside the running executable or one folder up, which
    /// is where cargo puts it for an example or a test.
    pub fn locate() -> io::Result<WorkerCommand> {
        if let Some(exe) = std::env::var_os("FUNDACAD_ENGINE_EXE") {
            return Ok(WorkerCommand::new(exe));
        }
        let name = format!("fundacad-engine{}", std::env::consts::EXE_SUFFIX);
        let here = std::env::current_exe()?;
        here.ancestors()
            .skip(1)
            .take(2)
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
            .map(WorkerCommand::new)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no {name} beside {}", here.display())))
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> WorkerCommand {
        self.env.push((key.into(), value.into()));
        self
    }
}

pub(crate) enum FromWorker {
    Frame(u64, Message, usize),
    Ended(u64, String),
}

pub(crate) enum Worker {
    Process(Process),
    Here(InProcess),
}

impl Worker {
    pub fn spawn(cmd: &WorkerCommand, generation: u64, to: Sender<Input>) -> io::Result<Worker> {
        Ok(match cmd.here {
            Some(start) => Worker::Here(InProcess::start(start, &cmd.env, generation, to)),
            None => Worker::Process(Process::spawn(cmd, generation, to)?),
        })
    }

    pub fn send(&mut self, text: String) -> io::Result<()> {
        match self {
            Worker::Process(p) => p.send(text),
            Worker::Here(h) => h.send(text),
        }
    }

    pub fn stalled_at(&self, grace: Duration) -> Option<Instant> {
        match self {
            Worker::Process(p) => p.stalled_at(grace),
            Worker::Here(_) => None,
        }
    }

    /// Ends the worker and says how it ended, with the last lines it wrote to stderr.
    pub fn reap(self) -> (String, Vec<String>) {
        match self {
            Worker::Process(p) => p.reap(),
            Worker::Here(_) => ("it was stopped".into(), Vec::new()),
        }
    }

    pub fn kill(&mut self) {
        match self {
            Worker::Process(p) => p.kill(),
            Worker::Here(h) => h.kill(),
        }
    }
}

pub(crate) struct Process {
    child: Child,
    /// To the thread that writes to the worker, so one that stops reading holds up only that.
    out: Sender<Message>,
    unread: Arc<Mutex<Unread>>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    /// Closes when the stderr reader has read to the end.
    stderr_done: Option<Receiver<()>>,
    #[cfg(windows)]
    _job: Option<fundacad_engine::sandbox::Job>,
}

/// What the worker has not taken yet, and since when it took nothing.
struct Unread {
    count: usize,
    since: Instant,
}

impl Process {
    fn spawn(cmd: &WorkerCommand, generation: u64, to: Sender<Input>) -> io::Result<Process> {
        let mut c = Command::new(&cmd.exe);
        c.args(&cmd.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in &cmd.env {
            c.env(k, v);
        }
        let policy = std::env::var(fundacad_engine::sandbox::ENV).ok();
        let reduced = fundacad_engine::sandbox::worker_env(&mut c, cmd.temp.as_deref(), policy.as_deref());
        #[cfg(windows)]
        let (mut child, job) = spawn_in_job(&mut c, reduced)?;
        #[cfg(not(windows))]
        let mut child = {
            let _ = reduced;
            c.spawn()?
        };
        let threads = start_readers(&mut child, generation, to);
        let unread = Arc::new(Mutex::new(Unread { count: 0, since: Instant::now() }));
        let started = threads.and_then(|(stdin, tail, done)| Ok((start_writer(stdin, unread.clone())?, tail, done)));
        let (out, stderr_tail, stderr_done) = match started {
            Ok(t) => t,
            Err(e) => {
                let _ = end(child);
                return Err(e);
            }
        };
        Ok(Process {
            child,
            out,
            unread,
            stderr_tail,
            stderr_done,
            #[cfg(windows)]
            _job: job,
        })
    }

    /// `InvalidInput` when `text` is over the frame limit, the worker then goes on as it was.
    pub fn send(&mut self, text: String) -> io::Result<()> {
        if text.len() > MAX_PAYLOAD {
            let (is, limit) = (text.len().div_ceil(1 << 20), MAX_PAYLOAD >> 20);
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{is} MB, the limit is {limit} MB")));
        }
        let mut u = self.unread.lock().unwrap_or_else(|p| p.into_inner());
        if u.count == 0 {
            u.since = Instant::now();
        }
        u.count += 1;
        self.out.send(Message::Text(text)).map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    /// When the worker is given up for leaving what it was sent unread for `grace`, None while it has read it all.
    pub fn stalled_at(&self, grace: Duration) -> Option<Instant> {
        let u = self.unread.lock().unwrap_or_else(|p| p.into_inner());
        (u.count > 0).then(|| u.since + grace)
    }

    /// Ends the process and says how it ended, with the last lines it wrote to stderr. Its output already closed,
    /// so one still running is wedged.
    pub fn reap(mut self) -> (String, Vec<String>) {
        let how = match end(self.child) {
            Ok(s) => match s.code() {
                Some(fundacad_engine::EXIT_BREACH) => "it ended itself over a stalled job".into(),
                _ => s.to_string(),
            },
            Err(e) => e.to_string(),
        };
        // The panic message is usually the last thing it wrote, still in the pipe when stdout closed.
        if let Some(done) = self.stderr_done.take() {
            let _ = done.recv_timeout(Duration::from_millis(500));
        }
        let tail = self.stderr_tail.lock().unwrap_or_else(|p| p.into_inner()).iter().cloned().collect();
        (how, tail)
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

/// Killing a process can return before the system has finished its I/O. The driver also serves synchronous edits.
fn end(mut child: Child) -> io::Result<std::process::ExitStatus> {
    let _ = child.kill();
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if began.elapsed() >= Duration::from_millis(500) {
            std::thread::Builder::new().name("engine-exit".into()).spawn(move || child.wait())?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Ends at the first failed write, the reader then reports how the worker ended.
fn start_writer(mut stdin: ChildStdin, unread: Arc<Mutex<Unread>>) -> io::Result<Sender<Message>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("engine-writes".into()).spawn(move || {
        for m in rx {
            if write_message(&mut stdin, &m).is_err() {
                return;
            }
            let mut u = unread.lock().unwrap_or_else(|p| p.into_inner());
            u.count -= 1;
            u.since = Instant::now();
        }
    })?;
    Ok(tx)
}

type Readers = (ChildStdin, Arc<Mutex<VecDeque<String>>>, Option<Receiver<()>>);

fn start_readers(child: &mut Child, generation: u64, to: Sender<Input>) -> io::Result<Readers> {
    let stdin = child.stdin.take().ok_or_else(|| io::Error::other("no worker stdin"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| io::Error::other("no worker stdout"))?;
    let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
    let mut stderr_done = None;
    if let Some(stderr) = child.stderr.take() {
        let tail = stderr_tail.clone();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        stderr_done = Some(done_rx);
        std::thread::Builder::new().name("engine-stderr".into()).spawn(move || {
            let _done = done_tx;
            let mut r = BufReader::new(stderr);
            let mut raw = Vec::new();
            loop {
                raw.clear();
                match r.read_until(b'\n', &mut raw) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let line = String::from_utf8_lossy(&raw).trim_end_matches(['\r', '\n']).to_owned();
                // Never eprintln: with nobody reading our stderr it panics, and a worker whose stderr is not
                // drained blocks on its next log line mid job.
                let _ = writeln!(io::stderr(), "[engine] {line}");
                let mut t = tail.lock().unwrap_or_else(|p| p.into_inner());
                if t.len() == STDERR_KEEP {
                    t.pop_front();
                }
                t.push_back(line);
            }
        })?;
    }
    std::thread::Builder::new().name("engine-frames".into()).spawn(move || loop {
        match read_message(&mut stdout) {
            Ok(Some(m)) => {
                let n = m.payload().len() + 5;
                if to.send(Input::Worker(FromWorker::Frame(generation, m, n))).is_err() {
                    return;
                }
            }
            Ok(None) => {
                let _ = to.send(Input::Worker(FromWorker::Ended(generation, "the worker closed its output".into())));
                return;
            }
            Err(e) => {
                let _ =
                    to.send(Input::Worker(FromWorker::Ended(generation, format!("bad frame from the worker: {e}"))));
                return;
            }
        }
    })?;
    Ok((stdin, stderr_tail, stderr_done))
}

/// Each worker runs in its own job, part of its reduced rights: it ends with the app and starts no process.
#[cfg(windows)]
fn spawn_in_job(cmd: &mut Command, reduced: bool) -> io::Result<(Child, Option<fundacad_engine::sandbox::Job>)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !reduced {
        return Ok((cmd.creation_flags(CREATE_NO_WINDOW).spawn()?, None));
    }
    let (child, job) = fundacad_engine::sandbox::Job::spawn(cmd, CREATE_NO_WINDOW)?;
    let job = job.inspect_err(|e| {
        let _ = writeln!(io::stderr(), "[engine] runs outside its job, {e}");
    });
    Ok((child, job.ok()))
}
