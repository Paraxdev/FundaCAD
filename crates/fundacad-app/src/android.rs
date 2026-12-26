//! Where an APK starts the app: `GpuiActivity` loads this crate as a library, and android-activity calls `android_main`
//! on a thread of its own.

use std::path::Path;

use gpui_android::AndroidApp;

#[no_mangle]
fn android_main(app: AndroidApp) {
    gpui_android::init(app.clone());
    if let Some(files) = app.internal_data_path() {
        point_at(&files);
    }
    if let Some(libs) = gpui_android::native_library_dir(&app) {
        // Only programs in this folder may run, and only names like a library's are unpacked into it.
        std::env::set_var("FUNDACAD_ENGINE_EXE", Path::new(&libs).join("libfundacad_engine.so"));
    }
    crate::app();
    // A later activity must not meet this run's statics.
    std::process::exit(0);
}

/// Android gives an app no home folder, and its temp folder is not writable.
fn point_at(files: &Path) {
    let cache = files.parent().unwrap_or(files).join("cache");
    for (key, dir) in [
        ("HOME", files.to_path_buf()),
        ("XDG_CONFIG_HOME", files.join("config")),
        ("XDG_DATA_HOME", files.join("data")),
        ("XDG_CACHE_HOME", cache.clone()),
        ("TMPDIR", cache),
        (crate::diag::logfile::DIR_ENV, files.join("logs")),
    ] {
        let _ = std::fs::create_dir_all(&dir);
        std::env::set_var(key, dir);
    }
}
