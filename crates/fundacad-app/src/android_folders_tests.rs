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
