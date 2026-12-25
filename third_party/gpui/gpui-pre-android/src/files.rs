//! The system's file picker. What it gives are paths in the app's own folder, written back by `Documents.java`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

use futures::channel::oneshot;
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

/// Offers one of the app's own files to the other apps.
pub fn share(path: &Path) {
    if let Some(app) = crate::platform::app() {
        call_with_text(&app, jni_str!("shareFile"), &path.to_string_lossy());
    }
}
