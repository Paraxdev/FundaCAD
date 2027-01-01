use std::path::Path;

use super::follow;

#[test]
fn a_recent_document_is_found_again_after_an_update_moved_the_app() {
    let config = std::env::temp_dir().join(format!("fundacad-ios-follow-{}", std::process::id()));
    std::fs::create_dir_all(&config).unwrap();
    let settings = config.join("settings.json");
    std::fs::write(&settings, r#"{"recent":["/App/one/Documents/a.funda"],"other":1}"#).unwrap();
    follow(&config, Path::new("/App/one")).unwrap();
    assert!(std::fs::read_to_string(&settings).unwrap().contains("/App/one/Documents"));
    follow(&config, Path::new("/App/two")).unwrap();
    let moved = std::fs::read_to_string(&settings).unwrap();
    std::fs::remove_dir_all(&config).unwrap();
    assert_eq!(moved, r#"{"recent":["/App/two/Documents/a.funda"],"other":1}"#);
}
