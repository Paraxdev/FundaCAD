//! The way into `GpuiActivity` and back. Java calls from the UI thread, so what it says waits in a queue for the loop.

use std::path::PathBuf;
use std::sync::Mutex;

use android_activity::{AndroidApp, AndroidAppWaker};
use jni::{
    Env, EnvUnowned, JavaVM,
    errors::{Error, LogErrorAndDefault},
    jni_sig, jni_str,
    objects::{JClass, JObject, JString},
    sys::{jfloat, jint},
};

use crate::text::Edit;

pub(crate) enum News {
    Text(Edit),
    /// The height the on screen keyboard covers, in physical pixels.
    Keyboard(i32),
    /// What system bars and cutouts cover of the surface, left, top, right and bottom in physical pixels.
    Edges([i32; 4]),
    /// The system's font size setting, 1 by default.
    Font(f32),
    Files(i32, Vec<PathBuf>),
}

static INBOX: Mutex<Vec<News>> = Mutex::new(Vec::new());
static WAKER: Mutex<Option<AndroidAppWaker>> = Mutex::new(None);

pub(crate) fn wake_with(waker: AndroidAppWaker) {
    *WAKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(waker);
}

pub(crate) fn news() -> Vec<News> {
    std::mem::take(&mut *INBOX.lock().unwrap_or_else(|e| e.into_inner()))
}

fn tell(news: News) {
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).push(news);
    if let Some(waker) = &*WAKER.lock().unwrap_or_else(|e| e.into_inner()) {
        waker.wake();
    }
}

fn string(env: &mut EnvUnowned<'_>, text: JString<'_>) -> Option<String> {
    env.with_env(|env| -> Result<_, Error> {
        if text.is_null() { Ok(None) } else { text.try_to_string(env).map(Some) }
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onText<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    kind: jint,
    text: JString<'a>,
    before: jint,
    after: jint,
) {
    let text = string(&mut env, text).unwrap_or_default();
    if let Some(edit) = crate::text::edit(kind, text, before, after) {
        tell(News::Text(edit));
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onKeyboard<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
    bottom: jint,
) {
    tell(News::Keyboard(bottom.max(0)));
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onEdges<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) {
    tell(News::Edges([left, top, right, bottom].map(|v| v.max(0))));
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onFont<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
    scale: jfloat,
) {
    tell(News::Font(scale));
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onFiles<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    request: jint,
    paths: JString<'a>,
) {
    let paths = string(&mut env, paths).unwrap_or_default();
    tell(News::Files(request, paths.lines().map(PathBuf::from).collect()));
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onPicked<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    folder: JString<'a>,
    uri: JString<'a>,
) -> JString<'a> {
    let (folder, uri) = (string(&mut env, folder), string(&mut env, uri));
    let path = folder.zip(uri).and_then(|(folder, uri)| crate::files::keeper()?.take(&folder, &uri));
    env.with_env(|env| -> Result<_, Error> {
        match path {
            Some(path) => env.new_string(path.to_string_lossy()),
            None => Ok(JString::null()),
        }
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onWritten<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    path: JString<'a>,
) {
    if let Some((path, keeper)) = string(&mut env, path).zip(crate::files::keeper()) {
        keeper.written(PathBuf::from(path).as_path());
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_fundacad_gpui_GpuiActivity_onInstaller<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    request: jint,
    answer: jint,
    why: JString<'a>,
) {
    let why = string(&mut env, why).unwrap_or_default();
    crate::installer::answered(request, crate::installer::Answer::read(answer, why));
}

/// Runs `body` with the activity. A failure is logged as `what`, a Java exception with it.
pub(crate) fn with_activity<T>(
    app: &AndroidApp,
    what: &str,
    body: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<T, Error>,
) -> Option<T> {
    let result = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> Result<T, Error> {
            let raw = app.activity_as_ptr() as jni::sys::jobject;
            // SAFETY: a global reference of android-activity that lives as long as `app`, and `Cast` never deletes it.
            let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
            body(env, &activity)
        })
    });
    result.map_err(|e| log::warn!("{what} failed: {e}")).ok()
}

/// Calls a method of `GpuiActivity` that takes one text and returns nothing.
pub(crate) fn call_with_text(app: &AndroidApp, method: &'static jni::strings::JNIStr, text: &str) {
    with_activity(app, "calling the activity", |env, activity| {
        let text = env.new_string(text)?;
        env.call_method(activity, method, jni_sig!((text: "java.lang.String") -> void), &[(&text).into()])?;
        Ok(())
    });
}

pub(crate) fn show_keyboard(app: &AndroidApp, shown: bool) {
    ask_keyboard(app, if shown { jni_str!("showKeyboard") } else { jni_str!("hideKeyboard") });
}

/// Drops what the input method is composing.
pub(crate) fn restart_keyboard(app: &AndroidApp) {
    ask_keyboard(app, jni_str!("restartKeyboard"));
}

fn ask_keyboard(app: &AndroidApp, method: &'static jni::strings::JNIStr) {
    with_activity(app, "asking for the keyboard", |env, activity| {
        env.call_method(activity, method, jni_sig!(() -> void), &[])?;
        Ok(())
    });
}

/// How the screen turns. The activity keeps it, as it asks for it before the app's own settings are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// Sideways on a phone, free on a tablet.
    Automatic = 0,
    Landscape = 1,
    Portrait = 2,
    /// As the system turns other apps.
    Device = 3,
}

pub fn set_rotation(rotation: Rotation) {
    let Some(app) = crate::platform::app() else { return };
    with_activity(&app, "turning the screen", |env, activity| {
        let which = jni::objects::JValue::Int(rotation as jint);
        env.call_method(activity, jni_str!("setRotation"), jni_sig!((which: jint) -> void), &[which])?;
        Ok(())
    });
}

/// Returns whether the activity accepted the dialog request.
pub fn show_startup_error(message: &str, close: &str) -> bool {
    let Some(app) = crate::platform::app() else { return false };
    with_activity(&app, "showing the startup error", |env, activity| {
        let message = env.new_string(message)?;
        let close = env.new_string(close)?;
        env.call_method(
            activity,
            jni_str!("showStartupError"),
            jni_sig!((message: "java.lang.String", close: "java.lang.String") -> void),
            &[(&message).into(), (&close).into()],
        )?;
        Ok(())
    })
    .is_some()
}

/// Where the installer unpacked the app's native files, the only place it may run a program from.
pub fn native_library_dir(app: &AndroidApp) -> Option<PathBuf> {
    with_activity(app, "finding the native folder", |env, activity| {
        let info = env
            .call_method(
                activity,
                jni_str!("getApplicationInfo"),
                jni_sig!(() -> "android.content.pm.ApplicationInfo"),
                &[],
            )?
            .l()?;
        let dir = env.get_field(&info, jni_str!("nativeLibraryDir"), jni_sig!("java.lang.String"))?.l()?;
        env.cast_local::<JString>(dir)?.try_to_string(env)
    })
    .map(PathBuf::from)
}
