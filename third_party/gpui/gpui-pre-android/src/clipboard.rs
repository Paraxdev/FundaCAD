// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! The system clipboard (`ClipboardManager`), text only.

use android_activity::AndroidApp;
use jni::{
    jni_sig, jni_str,
    objects::{JObject, JString, JValue},
};

use crate::java::with_activity;

/// The text on the clipboard. `None` when it is empty, holds no text, or the system withholds it
/// (Android 10+ only shows the clipboard to the focused app).
pub(crate) fn read(app: &AndroidApp) -> Option<String> {
    with_activity(app, "reading the clipboard", |env, activity| {
        let manager = service(env, activity)?;
        let clip = env
            .call_method(&manager, jni_str!("getPrimaryClip"), jni_sig!(() -> "android.content.ClipData"), &[])?
            .l()?;
        if clip.is_null() {
            return Ok(None);
        }
        let count = env.call_method(&clip, jni_str!("getItemCount"), jni_sig!(() -> jint), &[])?.i()?;
        if count < 1 {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                jni_str!("getItemAt"),
                jni_sig!((jint) -> "android.content.ClipData$Item"),
                &[JValue::Int(0)],
            )?
            .l()?;
        // `coerceToText` also turns a URI or an intent into text; the caller sees one string.
        let text = env
            .call_method(
                &item,
                jni_str!("coerceToText"),
                jni_sig!((ctx: "android.content.Context") -> "java.lang.CharSequence"),
                &[JValue::Object(activity)],
            )?
            .l()?;
        if text.is_null() {
            return Ok(None);
        }
        let text = env.call_method(&text, jni_str!("toString"), jni_sig!(() -> "java.lang.String"), &[])?.l()?;
        let text = env.cast_local::<JString>(text)?.try_to_string(env)?;
        Ok(Some(text))
    })
    .flatten()
}

pub(crate) fn write(app: &AndroidApp, text: &str) {
    with_activity(app, "writing the clipboard", |env, activity| {
        let manager = service(env, activity)?;
        let label = env.new_string("FundaCAD")?;
        let text = env.new_string(text)?;
        let clip = env
            .call_static_method(
                jni_str!("android/content/ClipData"),
                jni_str!("newPlainText"),
                jni_sig!((label: "java.lang.CharSequence", text: "java.lang.CharSequence") -> "android.content.ClipData"),
                &[JValue::Object(&label), JValue::Object(&text)],
            )?
            .l()?;
        env.call_method(
            &manager,
            jni_str!("setPrimaryClip"),
            jni_sig!((clip: "android.content.ClipData") -> void),
            &[JValue::Object(&clip)],
        )?;
        Ok(())
    });
}

fn service<'local>(env: &mut jni::Env<'local>, activity: &JObject<'_>) -> Result<JObject<'local>, jni::errors::Error> {
    let name = env.new_string("clipboard")?;
    env.call_method(
        activity,
        jni_str!("getSystemService"),
        jni_sig!((name: "java.lang.String") -> "java.lang.Object"),
        &[JValue::Object(&name)],
    )?
    .l()
}
