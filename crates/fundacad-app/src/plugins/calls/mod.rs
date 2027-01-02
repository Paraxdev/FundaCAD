//! The calls of a package's logic that leave the app: requests, programs, exports and keys. Each waits for the
//! person's word the first time, runs off the UI thread and comes back as a reply event.

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;

pub mod export;
pub mod net;
pub mod programs;
pub mod show;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, App, AppContext as _};
use serde_json::json;

use super::ledger::{self, lock, Word, LOCAL, NETWORK, PROGRAM, SECRETS};
use super::logic::{Event, UiEvent};
use super::onshape::keystore;
use super::printing::slicer;
use super::running::{self, live, Running};
use crate::i18n::tr;
use crate::overlay::{self, Choice};

/// The reply body of what the person cancelled, which the logic leaves unsaid.
pub const CANCELLED: &str = "cancelled";
pub const REFUSED: &str = "refused";
/// Calls of one plugin under way at once, the ones waiting for an answer included.
pub const MAX_JOBS: usize = 4;
/// Threads one plugin may hold, a cancelled request keeping its own until its connection gives up.
const MAX_WORKERS: usize = 8;
const TICK: Duration = Duration::from_millis(100);

#[derive(Debug, PartialEq)]
pub struct Call {
    pub request: u64,
    pub what: What,
}

#[derive(Debug, PartialEq)]
pub enum What {
    Http(net::Ask),
    Key {
        name: String,
        label: String,
        origin: String,
    },
    List,
    Pick,
    /// A program just picked, told to the plugin once it is allowed.
    Entry(PathBuf),
    Start {
        path: PathBuf,
        args: Vec<programs::Arg>,
        once: bool,
    },
    Export(export::Ask),
}

impl What {
    /// The grant and the one address or program of it the person is asked about.
    fn needs(&self) -> Option<(&'static str, String)> {
        match self {
            What::Http(ask) => Some((ask.target.grant, ask.target.item())),
            What::Start { path, .. } | What::Entry(path) => Some((PROGRAM, path.to_string_lossy().into_owned())),
            What::Key { .. } | What::List | What::Pick | What::Export(_) => None,
        }
    }
}

struct Job {
    request: u64,
    text: String,
    item: Option<(&'static str, String)>,
    began: Instant,
    far: (u64, Option<u64>),
    stop: Arc<AtomicBool>,
    engine: Option<export::Asked>,
}

impl Job {
    fn end(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some((client, of)) = &self.engine {
            if let Some(client) = client.upgrade() {
                client.of(*of).cancel();
            }
        }
    }
}

struct Asked {
    grant: &'static str,
    item: String,
    waiting: Vec<(u64, What)>,
}

/// What a running plugin has under way outside the app.
#[derive(Default)]
pub struct Calls {
    jobs: RefCell<Vec<Job>>,
    asked: RefCell<Vec<Asked>>,
    /// Calls whose dialog is open.
    open: Cell<usize>,
    workers: Arc<AtomicUsize>,
    /// The files doc-export wrote, by the name the plugin knows.
    exports: RefCell<BTreeMap<String, PathBuf>>,
    sessions: RefCell<slicer::Sessions<Child>>,
}

impl Calls {
    fn busy(&self) -> usize {
        self.jobs.borrow().len() + self.open.get() + self.asked.borrow().iter().map(|a| a.waiting.len()).sum::<usize>()
    }

    fn take(&self, request: u64) -> Option<Job> {
        let mut jobs = self.jobs.borrow_mut();
        let at = jobs.iter().position(|j| j.request == request)?;
        Some(jobs.remove(at))
    }

    /// Ends everything under way, as when the plugin stops.
    pub fn stop(&self) {
        self.asked.borrow_mut().clear();
        self.jobs.borrow_mut().drain(..).for_each(|j| j.end());
    }
}

/// A dialog that counts as a call under way until it is answered.
struct Open(Rc<Running>);

impl Open {
    fn new(r: &Rc<Running>) -> Open {
        r.calls.open.set(r.calls.open.get() + 1);
        Open(r.clone())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.calls.open.set(self.0.calls.open.get().saturating_sub(1));
    }
}

/// Answers a call on the next turn, since a plugin that asks again on every answer would never return from this one.
fn later(
    r: &Rc<Running>,
    request: u64,
    cx: &mut App,
    f: impl FnOnce(&Rc<Running>, &mut App) -> Result<String, String> + 'static,
) {
    let weak = Rc::downgrade(r);
    cx.spawn(async move |cx| {
        cx.update(|cx| {
            let Some(r) = live(&weak) else { return };
            let result = f(&r, cx);
            running::answer(&weak, request, result, cx);
        })
    })
    .detach();
}

pub fn run(r: &Rc<Running>, call: Call, cx: &mut App) {
    let Call { request, what } = call;
    if r.calls.busy() >= MAX_JOBS {
        return later(r, request, cx, |_, _| Err(format!("at most {MAX_JOBS} calls run at a time")));
    }
    let Some((grant, item)) = what.needs() else { return go(r, request, what, cx) };
    let word = lock(r.ledger()).word(grant, &item);
    match word {
        Word::Yes => go(r, request, what, cx),
        Word::No => later(r, request, cx, |_, _| Err(REFUSED.into())),
        Word::Ask => {
            let mut asked = r.calls.asked.borrow_mut();
            if let Some(a) = asked.iter_mut().find(|a| a.grant == grant && a.item == item) {
                return a.waiting.push((request, what));
            }
            asked.push(Asked { grant, item: item.clone(), waiting: vec![(request, what)] });
            drop(asked);
            ask(r, grant, item, cx);
        }
    }
}

fn window(cx: &App) -> Option<AnyWindowHandle> {
    cx.active_window().or_else(|| cx.windows().first().copied())
}

/// The question about one address or program and what Allow is told by, the program's own path.
fn question(plugin: &str, grant: &str, item: &str) -> (String, Option<String>) {
    match grant {
        NETWORK => (tr!("plugins.ask.network", name = plugin, host = item), None),
        LOCAL => (tr!("plugins.ask.local", name = plugin, host = item), None),
        _ => {
            let program = programs::label(Path::new(item));
            (tr!("plugins.ask.program", name = plugin, program = &program), Some(item.to_owned()))
        }
    }
}

fn ask(r: &Rc<Running>, grant: &'static str, item: String, cx: &mut App) {
    let weak = Rc::downgrade(r);
    let (question, hint) = question(&r.name(), grant, &item);
    let question = match hint {
        Some(path) => format!("{question}\n{path}"),
        None => question,
    };
    // The window is held by the click that led here.
    cx.spawn(async move |cx| {
        let asked = cx.update(|cx| {
            let choices = vec![
                Choice::plain(crate::i18n::t("plugins.ask.allow")).icon("check"),
                Choice::plain(crate::i18n::t("plugins.ask.refuse")),
            ];
            window(cx)?.update(cx, |_, window, cx| overlay::confirm_held(window, cx, question, choices)).ok()
        });
        let pick = match asked {
            Some(rx) => rx.recv().await.ok().flatten(),
            None => None,
        };
        cx.update(|cx| decided(&weak, grant, &item, pick.map(|i| i == 0), cx));
    })
    .detach();
}

/// Keeps the person's word on `item`, then does or refuses what waited for it.
fn decided(weak: &Weak<Running>, grant: &'static str, item: &str, yes: Option<bool>, cx: &mut App) {
    let Some(r) = live(weak) else { return };
    let waiting = {
        let mut asked = r.calls.asked.borrow_mut();
        let at = asked.iter().position(|a| a.grant == grant && a.item == item);
        at.map(|at| asked.remove(at).waiting).unwrap_or_default()
    };
    match yes {
        Some(yes) => {
            let mut ledger = lock(r.ledger());
            ledger.set(grant, item, yes);
            if !yes {
                ledger.lose(grant);
            }
        }
        None => lock(r.ledger()).pass(grant, item),
    }
    for (request, what) in waiting {
        match yes {
            Some(true) => go(&r, request, what, cx),
            _ => later(&r, request, cx, |_, _| Err(REFUSED.into())),
        }
    }
    cx.refresh_windows();
}

fn go(r: &Rc<Running>, request: u64, what: What, cx: &mut App) {
    match what {
        What::Http(ask) => http(r, request, ask, cx),
        What::List => job(
            r,
            request,
            (crate::i18n::t("plugins.job.programs").to_string(), None),
            cx,
            |_, _| Ok(programs::slicers()),
            |_| &[],
            |r, found, _| found.map(|found| programs::list(&mut lock(r.ledger()), found).to_string()),
        ),
        What::Start { path, args, once } => later(r, request, cx, move |r, _| start(r, &path, args, once)),
        What::Export(ask) => write(r, request, &ask, cx),
        What::Key { name, label, origin } => key(r, request, name, label, origin, cx),
        What::Pick => pick(r, request, cx),
        What::Entry(path) => later(r, request, cx, move |r, _| {
            let mut ledger = lock(r.ledger());
            ledger.programs.insert(programs::id_of(&path), path.clone());
            Ok(programs::entry(&ledger, &path).to_string())
        }),
    }
}

/// Does `work` in the background under a stop flag, its progress told to the plugin, and answers with what `done`
/// makes of it. A job cancelled meanwhile has been answered, its result is dropped.
fn job<T: Send + 'static>(
    r: &Rc<Running>,
    request: u64,
    (text, item): (String, Option<(&'static str, String)>),
    cx: &mut App,
    work: impl FnOnce(&AtomicBool, &dyn Fn(u64, Option<u64>)) -> Result<T, String> + Send + 'static,
    missing: fn(&T) -> &[(Option<String>, String)],
    done: impl FnOnce(&Rc<Running>, Result<T, String>, Duration) -> Result<String, String> + 'static,
) {
    let workers = r.calls.workers.clone();
    if workers.load(Ordering::Relaxed) >= MAX_WORKERS {
        return later(r, request, cx, |_, _| Err("the requests cancelled before have not ended yet".into()));
    }
    workers.fetch_add(1, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    let began = Instant::now();
    r.calls.jobs.borrow_mut().push(Job {
        request,
        text,
        item,
        began,
        far: (0, None),
        stop: stop.clone(),
        engine: None,
    });
    let (tx, rx) = async_channel::unbounded();
    let task = cx.background_spawn(async move {
        let last = Cell::new(Instant::now());
        let progress = |done: u64, total: Option<u64>| {
            if last.get().elapsed() >= TICK {
                last.set(Instant::now());
                let _ = tx.try_send((done, total));
            }
        };
        let result = work(&stop, &progress);
        workers.fetch_sub(1, Ordering::Relaxed);
        result
    });
    let weak = Rc::downgrade(r);
    let heard = weak.clone();
    cx.spawn(async move |cx| {
        while let Ok(far) = rx.recv().await {
            cx.update(|cx| tell(&heard, request, far, cx));
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(show::AFTER).await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    cx.spawn(async move |cx| {
        let mut result = task.await;
        if let Ok(value) = &result {
            let Some(r) = live(&weak) else { return };
            if !r.calls.jobs.borrow().iter().any(|j| j.request == request) {
                return;
            }
            if !slicer::accepted(missing(value), cx).await {
                result = Err(CANCELLED.into());
            }
        }
        cx.update(|cx| {
            let Some(r) = weak.upgrade() else { return };
            if r.calls.take(request).is_none() || r.stopped() {
                return;
            }
            let result = done(&r, result, began.elapsed());
            running::answer(&weak, request, result, cx);
        })
    })
    .detach();
}

fn tell(weak: &Weak<Running>, request: u64, (done, total): (u64, Option<u64>), cx: &mut App) {
    let Some(r) = live(weak) else { return };
    match r.calls.jobs.borrow_mut().iter_mut().find(|j| j.request == request) {
        Some(j) => j.far = (done, total),
        None => return,
    }
    let value = json!({"done": done, "total": total}).to_string();
    let e = UiEvent { surface: String::new(), node: request.to_string(), action: "progress".into(), value };
    running::send(&r, Event::Ui(e), cx);
    cx.refresh_windows();
}

/// Stops a job or takes back a call that still waits for its answer. The plugin hears it was cancelled.
pub fn cancel(r: &Rc<Running>, request: u64, cx: &mut App) {
    if let Some(j) = r.calls.take(request) {
        j.end();
        if let Some((_, item)) = &j.item {
            lock(r.ledger()).did(ledger::DID_REQUEST, item, false, j.began.elapsed().as_millis() as u64, j.far.0);
        }
    } else {
        let mut asked = r.calls.asked.borrow_mut();
        let Some(a) = asked.iter_mut().find(|a| a.waiting.iter().any(|(id, _)| *id == request)) else { return };
        a.waiting.retain(|(id, _)| *id != request);
    }
    later(r, request, cx, |_, _| Err(CANCELLED.into()));
    cx.refresh_windows();
}

/// Ends what runs on a permission the person just took back.
pub fn revoked(r: &Rc<Running>, grant: &str, item: &str, cx: &mut App) {
    let mine = |j: &Job| j.item.as_ref().is_some_and(|(g, i)| *g == grant && i == item);
    let ids: Vec<u64> = r.calls.jobs.borrow().iter().filter(|j| mine(j)).map(|j| j.request).collect();
    ids.into_iter().for_each(|id| cancel(r, id, cx));
}

fn http(r: &Rc<Running>, request: u64, mut ask: net::Ask, cx: &mut App) {
    let (grant, item) = (ask.target.grant, ask.target.item());
    let (id, origin, ledger) = (r.id.clone(), ask.target.origin(), r.ledger().clone());
    let sent = ask.body.len() as u64;
    let allowed = net::rule(grant);
    let work = move |stop: &AtomicBool, progress: &dyn Fn(u64, Option<u64>)| {
        ask.fill(|name| {
            if lock(&ledger).key(name).is_none_or(|k| k.origin != origin) {
                return Err(format!("no key {name} is kept for {origin}"));
            }
            keystore::read(&id, name)?.ok_or_else(|| format!("the key {name} is no longer in the keychain"))
        })?;
        net::send(ask, allowed, stop, progress)
    };
    let text = tr!("plugins.job.request", host = &item);
    let target = item.clone();
    job(
        r,
        request,
        (text, Some((grant, item))),
        cx,
        work,
        |_| &[],
        move |r, got, took| {
            let ok = got.as_ref().is_ok_and(|g| g.status < 400);
            let bytes = sent + got.as_ref().map_or(0, |g| g.body.len() as u64);
            lock(r.ledger()).did(ledger::DID_REQUEST, &target, ok, took.as_millis() as u64, bytes);
            let got = got?;
            let body = json!({"status": got.status, "headers": got.headers, "size": got.body.len()}).to_string();
            r.keep_bytes(request, got.body);
            Ok(body)
        },
    );
}

fn write(r: &Rc<Running>, request: u64, ask: &export::Ask, cx: &mut App) {
    let (work, asked) = match export::prepare(r, ask, cx) {
        Ok(prepared) => prepared,
        Err(why) => return later(r, request, cx, |_, _| Err(why)),
    };
    let text = crate::i18n::t("plugins.job.export").to_string();
    job(
        r,
        request,
        (text, None),
        cx,
        |stop, _| work(stop),
        |w| &w.missing,
        move |r, written, took| {
            let w = written?;
            let path = w.staged.publish().map_err(|e| e.to_string())?;
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            lock(r.ledger()).did(ledger::DID_EXPORT, &file, true, took.as_millis() as u64, w.size);
            let body = json!({"file": file, "size": w.size, "preset": w.preset}).to_string();
            r.calls.exports.borrow_mut().insert(file, path);
            Ok(body)
        },
    );
    if let Some(j) = r.calls.jobs.borrow_mut().iter_mut().find(|j| j.request == request) {
        j.engine = Some(asked);
    }
}

fn start(r: &Rc<Running>, path: &Path, args: Vec<programs::Arg>, once: bool) -> Result<String, String> {
    let mut plain = Vec::new();
    for arg in args {
        plain.push(match arg {
            programs::Arg::Text(s) => s,
            programs::Arg::File(name) => {
                let exports = r.calls.exports.borrow();
                let file = exports.get(&name).filter(|p| p.is_file());
                file.ok_or_else(|| format!("no exported file {name}"))?.to_string_lossy().into_owned()
            }
        });
    }
    let began = Instant::now();
    let started = programs::start(path, &plain, once, &mut r.calls.sessions.borrow_mut());
    let took = began.elapsed().as_millis() as u64;
    lock(r.ledger()).did(ledger::DID_START, &path.to_string_lossy(), started.is_ok(), took, 0);
    let (started, focused) = started?;
    Ok(json!({"started": started, "focused": focused}).to_string())
}

/// The key's own question is the person's word: who asks, where it goes and that the plugin never sees it.
fn key(r: &Rc<Running>, request: u64, name: String, label: String, origin: String, cx: &mut App) {
    let word = lock(r.ledger()).word(SECRETS, &name);
    if word == Word::No {
        return later(r, request, cx, |_, _| Err(REFUSED.into()));
    }
    let label = r.text(&label);
    let question = tr!("plugins.ask.key", name = r.name(), key = &label, origin = &origin);
    let (open, weak) = (Open::new(r), Rc::downgrade(r));
    cx.spawn(async move |cx| {
        let asked = cx.update(|cx| {
            let choices = vec![
                Choice::primary(crate::i18n::t("plugins.ask.keep")).icon("check"),
                Choice::plain(crate::i18n::t("plugins.cancel")),
            ];
            window(cx)?.update(cx, |_, window, cx| overlay::confirm_secret(window, cx, question, choices)).ok()
        });
        let mut value = None;
        if let Some((rx, field)) = asked {
            if rx.recv().await == Ok(Some(0)) {
                value = Some(cx.update(|cx| field.read(cx).value().trim().to_owned()));
            }
        }
        drop(open);
        let Some(value) = value else {
            return cx.update(|cx| {
                let Some(r) = live(&weak) else { return };
                lock(r.ledger()).lose(SECRETS);
                running::answer(&weak, request, Err(REFUSED.into()), cx);
            });
        };
        let Some(id) = cx.update(|_| live(&weak).map(|r| r.id.clone())) else { return };
        let n = name.clone();
        let kept = cx.background_spawn(async move { keystore::keep(&id, &n, &value) }).await;
        cx.update(|cx| {
            let Some(r) = live(&weak) else { return };
            if kept.is_ok() {
                lock(r.ledger()).keep_key(&name, Some(ledger::Key { label, origin }));
            }
            running::answer(&weak, request, kept.map(|()| "kept".into()), cx);
        });
    })
    .detach();
}

fn pick(r: &Rc<Running>, request: u64, cx: &mut App) {
    let (open, weak) = (Open::new(r), Rc::downgrade(r));
    let title = tr!("plugins.ask.pickTitle", name = r.name());
    cx.spawn(async move |cx| {
        let dialog = cx.update(|cx| {
            window(cx)?.update(cx, |_, window, _| crate::files::dialog::file_dialog(window).set_title(title)).ok()
        });
        #[cfg(windows)]
        let dialog = dialog.map(|d| d.add_filter("EXE", &["exe"]));
        let file = match dialog {
            Some(d) => d.pick_file().await,
            None => None,
        };
        drop(open);
        cx.update(|cx| match file {
            Some(f) => picked(&weak, request, f.path(), cx),
            None => running::answer(&weak, request, Err(CANCELLED.into()), cx),
        });
    })
    .detach();
}

/// The program the person picked, which they are asked about at once unless they were before.
fn picked(weak: &Weak<Running>, request: u64, path: &Path, cx: &mut App) {
    let Some(r) = live(weak) else { return };
    if let Err(why) = programs::check(path) {
        return running::answer(weak, request, Err(why), cx);
    }
    let item = path.to_string_lossy().into_owned();
    let path = path.to_path_buf();
    if lock(r.ledger()).word(PROGRAM, &item) != Word::Yes {
        lock(r.ledger()).ask_about(PROGRAM, &item);
    }
    run(&r, Call { request, what: What::Entry(path) }, cx);
}
