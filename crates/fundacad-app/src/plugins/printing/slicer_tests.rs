use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-slicer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn windows_tries_program_files_then_the_user_install_then_x86() {
    let dirs = SystemDirs {
        os: "windows",
        home: Some("C:/Users/a".into()),
        local_data: Some("C:/Users/a/AppData/Local".into()),
        programs: vec!["C:/Program Files".into(), "C:/Program Files (x86)".into()],
    };
    let want = [
        join(Path::new("C:/Program Files"), "OrcaSlicer/orca-slicer.exe"),
        join(Path::new("C:/Users/a/AppData/Local"), "Programs/OrcaSlicer/orca-slicer.exe"),
        join(Path::new("C:/Program Files (x86)"), "OrcaSlicer/orca-slicer.exe"),
    ];
    assert_eq!(candidates(&dirs), want);
}

#[test]
fn macos_and_linux_try_their_install_places() {
    let mac = SystemDirs { os: "macos", home: Some("/Users/a".into()), ..Default::default() };
    assert_eq!(
        candidates(&mac),
        [
            PathBuf::from("/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer"),
            join(Path::new("/Users/a"), "Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer"),
        ]
    );
    let linux = SystemDirs { os: "linux", home: None, ..Default::default() };
    assert_eq!(
        candidates(&linux),
        [
            "/usr/bin/orca-slicer",
            "/usr/local/bin/orca-slicer",
            "/var/lib/flatpak/exports/bin/io.github.softfever.OrcaSlicer"
        ]
        .map(PathBuf::from)
    );
}

#[test]
fn a_stored_slicer_path_replaces_the_install_places() {
    assert_eq!(
        stored_program(Some(r#"{"slicer_path":" D:/Orca/orca.exe ","orca_datadir":""}"#)),
        Some("D:/Orca/orca.exe".into())
    );
    assert_eq!(stored_program(Some(r#"{"slicer_path":""}"#)), None);
    assert_eq!(stored_program(Some("not json")), None);
    assert_eq!(stored_program(None), None);
    let dir = scratch("stored");
    std::fs::write(dir.join(SETTINGS), r#"{"slicer_path":"D:/Orca/orca.exe"}"#).unwrap();
    let dirs = SystemDirs { os: "linux", ..Default::default() };
    assert_eq!(programs(Some(&dir), &dirs), [PathBuf::from("D:/Orca/orca.exe")]);
    assert_eq!(programs(None, &dirs), candidates(&dirs));
}

#[test]
fn the_first_existing_absolute_file_is_the_program() {
    let dir = scratch("first");
    let real = dir.join("orca.exe");
    std::fs::write(&real, b"").unwrap();
    let list = vec![dir.join("missing.exe"), PathBuf::from("orca.exe"), dir.clone(), real.clone()];
    assert_eq!(first_program(&list), Some(&real));
    assert_eq!(first_program(&list[..3]), None);
}

#[test]
fn nothing_starts_when_no_program_exists() {
    let dir = scratch("none");
    let model = dir.join("part.3mf");
    assert_eq!(launch(&[], &model).unwrap_err(), "no program was named");
    let missing = dir.join("orca.exe");
    assert_eq!(
        launch(std::slice::from_ref(&missing), &model).unwrap_err(),
        format!("no program found at {}", missing.display())
    );
}

#[test]
fn the_model_is_one_argument_with_no_shell() {
    let model = Path::new("C:/Temp/my part & co; rm -rf.3mf");
    let c = command(Path::new("C:/Orca/orca-slicer.exe"), model);
    assert_eq!(c.get_program(), "C:/Orca/orca-slicer.exe");
    assert_eq!(c.get_args().collect::<Vec<_>>(), [model.as_os_str()]);
}

#[test]
fn the_staging_name_is_a_safe_stem() {
    assert_eq!(staging_name("Bracket v2 (final)", "3mf"), "Bracket_v2__final_.3mf");
    assert_eq!(staging_name("", "stl"), "part.stl");
    assert_eq!(staging_name("../../etc", "3mf"), "______etc.3mf");
    assert_eq!(staging_name(&"x".repeat(200), "3mf").len(), 84);
}
