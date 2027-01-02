//! A document open on the engine worker through fundacad-client, or a plain STL.

#[cfg(test)]
#[path = "document_open_tests.rs"]
mod tests;

pub mod limits;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use fundacad_client::{Client, Doc, Event, Options, WorkerCommand};
use fundacad_format::fnda::Carried;
use serde_json::Value;

use crate::viewport::mesh;
use crate::viewport::scene::Body;

pub enum Opened {
    Stl(Body),
    Doc(Session),
}

/// The app's copy of the document beside the worker's. Every edit runs on both, so the two stay equal.
pub struct Session {
    pub client: Arc<Client>,
    pub events: Receiver<Event>,
    pub doc: Doc,
    pub blob_dir: PathBuf,
    pub read: Read,
    /// The revision of the latest edit handed to the engine, the opening load's at first.
    pub sent: u64,
    /// Follows every edit while a new extrude's operation goes by the sign of its depth.
    pub signed: Option<crate::tools::build::SignedOp>,
}

/// What reading a file found beside its document.
#[derive(Default)]
pub struct Read {
    pub hash: Option<String>,
    /// The sections of a binary file this build cannot read, each with its copy in the session's folder.
    pub carried: Vec<(Carried, PathBuf)>,
    /// Sections it could not even copy out.
    pub dropped: u64,
    pub repaired: bool,
}

/// What work beside the view needs of the open document: its engine link, its file and where its blobs unpack.
#[derive(Clone)]
pub struct Link {
    pub client: Arc<Client>,
    /// None while the document is in no file yet.
    pub path: Option<PathBuf>,
    pub blob_dir: PathBuf,
}

impl Link {
    /// What tells the document from every other, its file or the folder of its session.
    pub fn document(&self) -> &Path {
        self.path.as_deref().unwrap_or(&self.blob_dir)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.blob_dir);
    }
}

impl Session {
    pub fn link(&self, path: Option<&Path>) -> Link {
        Link { client: self.client.clone(), path: path.map(Path::to_path_buf), blob_dir: self.blob_dir.clone() }
    }

    /// The revision the edit made, None when it left the document as it was.
    pub fn edit(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
    ) -> Result<Option<u64>, String> {
        self.run_edit(f, false, false)
    }

    /// `edit`, held back from the engine until the next edit when `held`, see `Client::edit_held`.
    pub fn edit_as(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        held: bool,
    ) -> Result<Option<u64>, String> {
        self.run_edit(f, held, false)
    }

    /// `edit` that puts another document in the place of this one, which numbers its bodies by its own map alone.
    pub fn replace(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
    ) -> Result<Option<u64>, String> {
        self.run_edit(f, false, true)
    }

    fn run_edit(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        held: bool,
        whole: bool,
    ) -> Result<Option<u64>, String> {
        let signed = self.signed.clone();
        let before = Arc::new(self.doc.clone());
        let had = before.clone();
        let f = Arc::new(move |d: &mut Doc| {
            let before = d.clone();
            f(d)?;
            if !whole {
                crate::home::versions::keep_history(d, &had);
            }
            if let Some(s) = &signed {
                s.apply(d);
            }
            crate::tools::thread::keep_groove(d);
            if !whole {
                fundacad_core::body_ids::settle_edit(&before, d);
            }
            Ok(())
        });
        if let Err(why) = f(&mut self.doc) {
            self.doc = Arc::unwrap_or_clone(before);
            return Err(why);
        }
        let edited = match (held, whole) {
            (true, _) => self.client.edit_held(move |d| f(d)),
            (_, true) => self.client.replace(move |d| f(d)),
            _ => self.client.edit(move |d| f(d)),
        };
        match &edited {
            Ok(Some(r)) => self.sent = self.sent.max(*r),
            Ok(None) => {}
            Err(_) => self.doc = Arc::unwrap_or_clone(before),
        }
        edited
    }

    /// Takes over the body ids the builds recorded, which a save must hold and no person edited.
    pub fn learn_ids(&mut self) {
        if let Some(ids) = self.client.body_ids() {
            self.doc.insert("bodyIds".into(), ids);
        }
    }
}

/// What a file this version is too old to read is refused with.
pub fn too_new(path: &Path) -> String {
    crate::i18n::tr!("files.newerFormat", name = crate::files::drop::file_name(path))
}

fn read_file(path: &Path, blob_dir: &Path) -> Result<(Doc, Read), String> {
    let sections = blob_dir.join("sections");
    let input = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let (file, hash) = fundacad_format::container::open_document_hashed(input, blob_dir, Some(&sections))?;
    let Ok(Value::Object(mut doc)) = serde_json::from_str::<Value>(&file.document) else {
        return Err(format!("{} is not a document", path.display()));
    };
    fundacad_core::body_ids::settle_opened(&mut doc);
    fundacad_core::migrate::migrate(&mut doc).map_err(|_| too_new(path))?;
    let carried = file.carried.into_iter().map(|c| (c.clone(), sections.join(format!("{}.bin", c.hash)))).collect();
    let repaired = file.report.repaired_shards > 0 || file.report.used_backup_index;
    Ok((doc, Read { hash: Some(hash), carried, dropped: file.report.dropped_sections, repaired }))
}

/// `wake` runs on the engine thread after every event.
pub fn open(path: &Path, wake: impl Fn() + Send + Sync + 'static) -> Result<Opened, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "stl" {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        return mesh::load_stl(&bytes).map(Opened::Stl);
    }
    let blob_dir = session_blob_dir();
    match read_file(path, &blob_dir).and_then(|(doc, read)| Ok((start_in(doc, blob_dir.clone(), wake)?, read))) {
        Ok((mut session, read)) => {
            session.read = read;
            Ok(Opened::Doc(session))
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&blob_dir);
            Err(e)
        }
    }
}

/// A document that is in no file yet, such as a new one.
pub fn start(doc: Doc, wake: impl Fn() + Send + Sync + 'static) -> Result<Session, String> {
    start_in(doc, session_blob_dir(), wake)
}

/// A session the view does not show yet, for a file that may still be refused, and the channel its events wake it on.
pub struct Waiting {
    pub session: Session,
    pub woken: async_channel::Receiver<()>,
}

pub fn start_waiting(doc: Doc) -> Result<Waiting, String> {
    let (tx, woken) = async_channel::bounded::<()>(1);
    let session = start(doc, move || {
        let _ = tx.try_send(());
    })?;
    Ok(Waiting { session, woken })
}

/// Names the folder the sessions' own go into, for a system that clears the temp folder under a running app.
pub const SESSIONS_ENV: &str = "FUNDACAD_SESSIONS_DIR";

/// Each session has its own folder: the one it replaces removes its folder as it drops.
fn session_blob_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let all =
        std::env::var_os(SESSIONS_ENV).map_or_else(|| std::env::temp_dir().join("fundacad-app-blobs"), PathBuf::from);
    all.join(format!("{}-{n}", std::process::id()))
}

/// A `portable` build is its own engine, any other finds `fundacad-engine` beside it. FUNDACAD_ENGINE_EXE beats both.
fn worker_command() -> Result<WorkerCommand, String> {
    #[cfg(feature = "portable")]
    if std::env::var_os("FUNDACAD_ENGINE_EXE").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let mut command = WorkerCommand::new(exe);
            command.args = vec!["--engine".into(), "--stdio".into()];
            log::info!("engine: {} --engine --stdio", command.exe.display());
            return Ok(command);
        }
    }
    let command = WorkerCommand::locate().map_err(|e| format!("no engine: {e}, set FUNDACAD_ENGINE_EXE"))?;
    log::info!("engine: {}", command.exe.display());
    Ok(command)
}

fn start_in(doc: Doc, blob_dir: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Result<Session, String> {
    let command = limits::worker(crate::plugins::worker(worker_command()?));
    let options = Options { blob_dir: Some(blob_dir.clone()), notify: Some(Arc::new(wake)), ..Default::default() };
    let (client, events) = Client::spawn(command, options).map_err(|e| format!("the engine did not start: {e}"))?;
    let sent = client.load(doc.clone())?;
    let client = Arc::new(client);
    limits::follow(&client);
    #[cfg(test)]
    tests::end_with_this_test(&client);
    Ok(Session { client, events, doc, blob_dir, read: Read::default(), sent, signed: None })
}
