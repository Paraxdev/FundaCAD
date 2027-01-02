//! Android's own installer, for an APK of the running app. It asks the person before it installs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

use futures::channel::oneshot;
use jni::objects::JString;
use jni::{jni_sig, jni_str};

use crate::java::with_activity;

/// As the numbers of `Installer` in Java.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    NotAllowed,
    Allowed,
    /// Seldom seen, as Android ends the app while it replaces it.
    Installed,
    Declined,
    OtherKey,
    NoSpace,
    Older,
    Blocked,
    /// Not for this device or Android version.
    Unfit,
    Failed(String),
    NoAnswer,
}

impl Answer {
    pub(crate) fn read(answer: i32, why: String) -> Self {
        match answer {
            0 => Self::NotAllowed,
            1 => Self::Allowed,
            2 => Self::Installed,
            3 => Self::Declined,
            4 => Self::OtherKey,
            5 => Self::NoSpace,
            6 => Self::Older,
            7 => Self::Blocked,
            8 => Self::Unfit,
            10 => Self::NoAnswer,
            _ => Self::Failed(why),
        }
    }
}

static NEXT: AtomicI32 = AtomicI32::new(1);
static WAITING: Mutex<Option<HashMap<i32, oneshot::Sender<Answer>>>> = Mutex::new(None);

fn wait() -> (i32, oneshot::Receiver<Answer>) {
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(request, tx);
    (request, rx)
}

pub(crate) fn answered(request: i32, answer: Answer) {
    let waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|w| w.remove(&request));
    if let Some(tx) = waiting {
        let _ = tx.send(answer);
    }
}

/// The version code of the running app and the SHA-256 of its certificate in hex.
pub fn own() -> Option<(u64, String)> {
    let app = crate::platform::app()?;
    let said = with_activity(&app, "reading the app's version", |env, activity| {
        let said = env.call_method(activity, jni_str!("ownApp"), jni_sig!(() -> "java.lang.String"), &[])?.l()?;
        env.cast_local::<JString>(said)?.try_to_string(env)
    })?;
    let (code, cert) = said.split_once('\n')?;
    Some((code.parse().ok()?, cert.to_owned()))
}

/// The version code of the APK at `path`, whether it is this app, signed with the same key, and its version name. None
/// for no APK.
pub fn inspect(path: &Path) -> Option<(u64, bool, String)> {
    let app = crate::platform::app()?;
    let said = with_activity(&app, "reading an APK", |env, activity| {
        let path = env.new_string(path.to_string_lossy())?;
        let said = env
            .call_method(
                activity,
                jni_str!("inspectApp"),
                jni_sig!((path: "java.lang.String") -> "java.lang.String"),
                &[(&path).into()],
            )?
            .l()?;
        if said.is_null() { Ok(None) } else { env.cast_local::<JString>(said)?.try_to_string(env).map(Some) }
    })??;
    let mut lines = said.splitn(3, '\n');
    Some((lines.next()?.parse().ok()?, lines.next()? == "true", lines.next()?.to_owned()))
}

/// Whether the person lets this app ask for installs.
pub fn allowed() -> bool {
    asked(jni_str!("installsAllowed"))
}

/// Whether the network may cost money, such as mobile data.
pub fn metered() -> bool {
    asked(jni_str!("metered"))
}

fn asked(method: &'static jni::strings::JNIStr) -> bool {
    let answer = crate::platform::app().and_then(|app| {
        with_activity(&app, "asking Android", |env, activity| {
            env.call_method(activity, method, jni_sig!(() -> jboolean), &[])?.z()
        })
    });
    answer.unwrap_or(false)
}

/// Opens the setting behind [`allowed`], and answers with [`Answer::Allowed`] or [`Answer::NotAllowed`] when the person
/// is back. Android may end the app when the setting changes.
pub fn ask_allowed() -> oneshot::Receiver<Answer> {
    let (request, rx) = wait();
    let called = crate::platform::app().and_then(|app| {
        with_activity(&app, "opening the install setting", |env, activity| {
            env.call_method(activity, jni_str!("askInstalls"), jni_sig!((request: jint) -> void), &[request.into()])?;
            Ok(())
        })
    });
    if called.is_none() {
        answered(request, Answer::NotAllowed);
    }
    rx
}

/// Hands the APK at `path` to Android's installer. Blocks for the copy, so it is called on a thread that may wait.
pub fn install(path: &Path) -> oneshot::Receiver<Answer> {
    let (request, rx) = wait();
    let called = crate::platform::app().and_then(|app| {
        with_activity(&app, "handing over an update", |env, activity| {
            let path = env.new_string(path.to_string_lossy())?;
            env.call_method(
                activity,
                jni_str!("installApp"),
                jni_sig!((request: jint, path: "java.lang.String") -> void),
                &[request.into(), (&path).into()],
            )?;
            Ok(())
        })
    });
    if called.is_none() {
        answered(request, Answer::Failed(String::new()));
    }
    rx
}
