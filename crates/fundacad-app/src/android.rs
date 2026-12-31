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

fn point_at(files: &Path) {
    for (key, dir) in crate::android_folders::folders(files) {
        if key == crate::engine::SESSIONS_ENV {
            // An app that was killed left its own here.
            let _ = std::fs::remove_dir_all(&dir);
        }
        let _ = std::fs::create_dir_all(&dir);
        std::env::set_var(key, dir);
    }
}
