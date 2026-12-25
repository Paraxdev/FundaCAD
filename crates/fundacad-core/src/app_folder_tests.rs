use super::*;

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(v))
}

fn session(os: Os, vars: &[(&str, &str)]) -> Option<PathBuf> {
    let env = env(vars);
    session_file(&env, folder(os, &env))
}

fn path(p: &str) -> Option<PathBuf> {
    Some(PathBuf::from(p))
}

#[test]
fn the_session_file_is_in_fundacad_2s_folder_on_every_system() {
    let win = [("APPDATA", "D:/Roam ing/me"), ("USERPROFILE", "C:/Users/me"), ("HOME", "/home/me")];
    assert_eq!(session(Os::Windows, &win), path("D:/Roam ing/me/FundaCAD 2/session.json"));
    assert_eq!(session(Os::Windows, &win[1..]), path("C:/Users/me/AppData/Roaming/FundaCAD 2/session.json"));
    let unix = [("HOME", "/home/me"), ("XDG_CONFIG_HOME", "/var/app/config"), ("XDG_DATA_HOME", "/var/app/data")];
    assert_eq!(session(Os::Linux, &unix), path("/var/app/config/FundaCAD 2/session.json"));
    assert_eq!(session(Os::Linux, &unix[..1]), path("/home/me/.config/FundaCAD 2/session.json"));
    assert_eq!(session(Os::MacOs, &unix), path("/home/me/Library/Application Support/FundaCAD 2/session.json"));
}

#[test]
fn a_relative_or_empty_folder_from_the_system_is_not_used() {
    let relative = [("HOME", "/home/me"), ("XDG_CONFIG_HOME", "config")];
    assert_eq!(folder(Os::Linux, &env(&relative)), path("/home/me/.config/FundaCAD 2"));
    let empty = [("APPDATA", ""), ("USERPROFILE", "C:/Users/me"), (DIR_ENV, "")];
    assert_eq!(folder(Os::Windows, &env(&empty)), path("C:/Users/me/AppData/Roaming/FundaCAD 2"));
    for os in [Os::Windows, Os::MacOs, Os::Linux] {
        assert_eq!(session(os, &[]), None);
    }
}

#[test]
fn the_overrides_win_on_every_system() {
    let vars = [("APPDATA", "C:/r"), ("HOME", "/h"), (DIR_ENV, "/own"), (SESSION_FILE_ENV, "/tmp/other.json")];
    for os in [Os::Windows, Os::MacOs, Os::Linux] {
        assert_eq!(session(os, &vars), path("/tmp/other.json"));
        assert_eq!(session(os, &vars[..3]), path("/own/session.json"));
        assert_eq!(folder(os, &env(&vars)), path("/own"));
    }
}
