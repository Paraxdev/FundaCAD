//! GPUI on Android: a `NativeActivity` whose Java half is `java/dev/fundacad/gpui`, drawn by gpui-pre-wgpu.
//! Adapted from pgpui-platform-android (see third_party/gpui/README.md).

#[cfg(target_os = "android")]
mod callback_slot;
#[cfg(target_os = "android")]
mod clipboard;
#[cfg(target_os = "android")]
mod dispatcher;
#[cfg(target_os = "android")]
mod display;
#[cfg(target_os = "android")]
pub mod files;
#[cfg(target_os = "android")]
pub mod installer;
#[cfg(target_os = "android")]
mod java;
#[cfg(target_os = "android")]
mod keys;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod keyboard;
mod mouse;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod names;
#[cfg(target_os = "android")]
mod platform;
#[cfg(target_os = "android")]
mod raw_window;
mod scale;
mod text;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod touchpad;
#[cfg(target_os = "android")]
mod window;

#[cfg(target_os = "android")]
pub use android_activity::AndroidApp;
#[cfg(target_os = "android")]
pub use java::{Rotation, native_library_dir, set_rotation, show_startup_error};
#[cfg(target_os = "android")]
pub use platform::{current_platform, init};
