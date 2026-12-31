//! The system's file picker. What it gives are paths in the app's own folder, which a `Keeper` keeps like the document.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicI32, Ordering};

use futures::channel::oneshot;
use jni::objects::JString;
use jni::{jni_sig, jni_str};

use crate::java::{call_with_text, with_activity};

static NEXT: AtomicI32 = AtomicI32::new(100);
static WAITING: Mutex<Option<HashMap<i32, oneshot::Sender<Vec<PathBuf>>>>> = Mutex::new(None);

fn wait() -> (i32, oneshot::Receiver<Vec<PathBuf>>) {
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(request, tx);
    (request, rx)
}

pub(crate) fn answered(request: i32, paths: Vec<PathBuf>) {
    let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|w| w.remove(&request));
    if let Some(tx) = waiting {
        let _ = tx.send(paths);
    }
}

/// Files to open, none when the user backs out.
pub fn pick(many: bool) -> oneshot::Receiver<Vec<PathBuf>> {
    let (request, rx) = wait();
    if let Some(app) = crate::platform::app() {
        with_activity(&app, "opening the file picker", |env, activity| {
            env.call_method(
                activity,
                jni_str!("pickFiles"),
                jni_sig!((request: jint, many: jboolean) -> void),
                &[request.into(), many.into()],
            )?;
            Ok(())
        });
    }
    rx
}

/// A place for a new file, none when the user backs out.
pub fn create(name: &str) -> oneshot::Receiver<Vec<PathBuf>> {
    let (request, rx) = wait();
    if let Some(app) = crate::platform::app() {
        with_activity(&app, "opening the file picker", |env, activity| {
            let name = env.new_string(name)?;
            env.call_method(
                activity,
                jni_str!("createFile"),
                jni_sig!((request: jint, name: "java.lang.String") -> void),
                &[request.into(), (&name).into()],
            )?;
            Ok(())
        });
    }
    rx
}

/// Keeps the app's own copies of picked documents. Both are called on a thread that may wait.
pub trait Keeper: Send + Sync {
    /// The path of the copy of the document at `uri`. `folder` is the name this document always gets.
    fn take(&self, folder: &str, uri: &str) -> Option<PathBuf>;
    /// A file was written in a folder that is watched.
    fn written(&self, path: &Path);
}

static KEEPER: OnceLock<Box<dyn Keeper>> = OnceLock::new();

pub fn keep_with(keeper: Box<dyn Keeper>) {
    let _ = KEEPER.set(keeper);
}

pub(crate) fn keeper() -> Option<&'static dyn Keeper> {
    KEEPER.get().map(|k| &**k)
}

fn copy(uri: &str, path: &Path, back: bool) -> Result<(), String> {
    let failed = || "the system did not answer".to_owned();
    let app = crate::platform::app().ok_or_else(failed)?;
    let answer = with_activity(&app, "copying a document", |env, activity| {
        let uri = env.new_string(uri)?;
        let path = env.new_string(path.to_string_lossy())?;
        let why = env
            .call_method(
                activity,
                jni_str!("copyDocument"),
                jni_sig!((uri: "java.lang.String", path: "java.lang.String", back: jboolean) -> "java.lang.String"),
                &[(&uri).into(), (&path).into(), back.into()],
            )?
            .l()?;
        if why.is_null() { Ok(None) } else { env.cast_local::<JString>(why)?.try_to_string(env).map(Some) }
    });
    match answer {
        Some(None) => Ok(()),
        Some(Some(why)) => Err(why),
        None => Err(failed()),
    }
}

/// Copies the document at `uri` into the app's file `to`.
pub fn read(uri: &str, to: &Path) -> Result<(), String> {
    copy(uri, to, false)
}

/// Writes the app's file `from` over the document at `uri`.
pub fn write(uri: &str, from: &Path) -> Result<(), String> {
    copy(uri, from, true)
}

/// The name the person sees the document under.
pub fn name(uri: &str) -> String {
    let named = crate::platform::app().and_then(|app| {
        with_activity(&app, "asking for a document's name", |env, activity| {
            let uri = env.new_string(uri)?;
            let name = env
                .call_method(
                    activity,
                    jni_str!("documentName"),
                    jni_sig!((uri: "java.lang.String") -> "java.lang.String"),
                    &[(&uri).into()],
                )?
                .l()?;
            env.cast_local::<JString>(name)?.try_to_string(env)
        })
    });
    named.unwrap_or_else(|| "document".into())
}

/// Tells the keeper of what is written into `folder` from now on.
pub fn watch(folder: &Path) {
    if let Some(app) = crate::platform::app() {
        call_with_text(&app, jni_str!("watchFolder"), &folder.to_string_lossy());
    }
}

/// Gives up the lasting permission for the document at `uri`.
pub fn release(uri: &str) {
    if let Some(app) = crate::platform::app() {
        call_with_text(&app, jni_str!("releaseDocument"), uri);
    }
}

/// The documents an older version of this crate kept copies of, each with its folder, file name and uri.
pub fn old_links() -> Vec<[String; 3]> {
    let all = crate::platform::app().and_then(|app| {
        with_activity(&app, "reading the old document links", |env, activity| {
            let all = env
                .call_method(activity, jni_str!("oldLinks"), jni_sig!(() -> "java.lang.String"), &[])?
                .l()?;
            env.cast_local::<JString>(all)?.try_to_string(env)
        })
    });
    let all = all.unwrap_or_default();
    let lines: Vec<&str> = all.lines().collect();
    lines.chunks_exact(3).map(|l| [l[0], l[1], l[2]].map(str::to_owned)).collect()
}

pub fn forget_old_links() {
    if let Some(app) = crate::platform::app() {
        with_activity(&app, "clearing the old document links", |env, activity| {
            env.call_method(activity, jni_str!("forgetOldLinks"), jni_sig!(() -> void), &[])?;
            Ok(())
        });
    }
}

/// Offers one of the app's own files to the other apps.
pub fn share(path: &Path) {
    if let Some(app) = crate::platform::app() {
        call_with_text(&app, jni_str!("shareFile"), &path.to_string_lossy());
    }
}
