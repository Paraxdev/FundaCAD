use std::path::Path;

use super::folders;

#[test]
fn only_what_can_be_made_again_is_in_the_folder_the_system_empties() {
    let folders = folders(Path::new("/data/user/0/app/files"));
    let emptied: Vec<&str> = folders.iter().filter(|(_, d)| d.ends_with("cache")).map(|(key, _)| *key).collect();
    assert_eq!(emptied, ["XDG_CACHE_HOME", "TMPDIR"]);
    let sessions = folders.iter().find(|(key, _)| *key == crate::engine::SESSIONS_ENV).unwrap();
    assert_eq!(sessions.1, Path::new("/data/user/0/app/files/sessions"));
}

/// The names of `configChanges` in platform 34. A change that is not listed ends the activity, and the app with it.
const CHANGES: [&str; 18] = [
    "mcc",
    "mnc",
    "locale",
    "touchscreen",
    "keyboard",
    "keyboardHidden",
    "navigation",
    "orientation",
    "screenLayout",
    "uiMode",
    "screenSize",
    "smallestScreenSize",
    "density",
    "layoutDirection",
    "colorMode",
    "grammaticalGender",
    "fontScale",
    "fontWeightAdjustment",
];

#[test]
fn the_activity_takes_every_change_of_the_system_in_place() {
    let manifest = include_str!("../../../packaging/fc2/android/AndroidManifest.xml");
    let (_, after) = manifest.split_once("android:configChanges=\"").unwrap();
    let listed: Vec<&str> = after.split('"').next().unwrap().split('|').collect();
    let missing: Vec<&&str> = CHANGES.iter().filter(|c| !listed.contains(c)).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
