use super::*;

fn runnable(_p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(_p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-slicer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A machine laid out as a list of files, folders listed from it.
struct Fake(Vec<PathBuf>);

impl Probe for Fake {
    fn is_file(&self, p: &Path) -> bool {
        self.0.iter().any(|f| f == p)
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in &self.0 {
            let Ok(rest) = f.strip_prefix(dir) else { continue };
            if let Some(first) = rest.components().next() {
                let name = first.as_os_str().to_string_lossy().into_owned();
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }
}

fn windows() -> SystemDirs {
    SystemDirs {
        os: "windows",
        home: Some("C:/Users/a".into()),
        local_data: Some("C:/Users/a/AppData/Local".into()),
        programs: vec!["C:/Program Files".into(), "C:/Program Files (x86)".into()],
    }
}

fn found(dirs: &SystemDirs, files: &[PathBuf]) -> Vec<(Kind, PathBuf, String)> {
    detect(dirs, &Fake(files.to_vec())).into_iter().map(|i| (i.kind, i.path, i.label)).collect()
}

#[test]
fn windows_finds_orca_bambu_and_prusa_forks_in_program_files_and_the_user_folder() {
    let pf = Path::new("C:/Program Files");
    let user = Path::new("C:/Users/a/AppData/Local/Programs");
    let files = [
        join(pf, "PrusaSlicer+BOSS/prusa-slicer.exe"),
        join(pf, "OrcaSlicer/orca-slicer.exe"),
        join(pf, "Bambu Studio/bambu-studio.exe"),
        join(user, "OrcaSlicer Nightly/orca-slicer.exe"),
        join(pf, "Prusa3D/PrusaSlicer/prusa-slicer.exe"),
        join(pf, "OrcaSlicer Broken/readme.txt"),
    ];
    assert_eq!(
        found(&windows(), &files),
        [
            (Kind::Orca, files[1].clone(), "OrcaSlicer".into()),
            (Kind::Orca, files[3].clone(), "OrcaSlicer Nightly".into()),
            (Kind::Bambu, files[2].clone(), "Bambu Studio".into()),
            (Kind::Prusa, files[4].clone(), "PrusaSlicer".into()),
            (Kind::Prusa, files[0].clone(), "PrusaSlicer+BOSS".into()),
        ]
    );
    assert!(found(&windows(), &[]).is_empty());
}

#[test]
fn macos_and_linux_find_bundles_packages_flatpaks_and_appimages() {
    let mac = SystemDirs { os: "macos", home: Some("/Users/a".into()), ..Default::default() };
    let files = [
        PathBuf::from("/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer"),
        join(Path::new("/Users/a"), "Applications/BambuStudio.app/Contents/MacOS/BambuStudio"),
    ];
    assert_eq!(
        found(&mac, &files),
        [(Kind::Orca, files[0].clone(), "OrcaSlicer".into()), (Kind::Bambu, files[1].clone(), "BambuStudio".into())]
    );
    let linux = SystemDirs { os: "linux", home: Some("/home/a".into()), ..Default::default() };
    let home = Path::new("/home/a");
    let files = [
        join(home, "Applications/OrcaSlicer_Linux_AppImage_V2.3.1.AppImage"),
        PathBuf::from("/var/lib/flatpak/exports/bin/io.github.softfever.OrcaSlicer"),
        PathBuf::from("/usr/bin/prusa-slicer"),
        join(home, ".local/share/flatpak/exports/bin/com.bambulab.BambuStudio"),
    ];
    assert_eq!(
        found(&linux, &files),
        [
            (Kind::Orca, files[1].clone(), "OrcaSlicer".into()),
            (Kind::Orca, files[0].clone(), "OrcaSlicer_Linux_AppImage_V2.3.1".into()),
            (Kind::Bambu, files[3].clone(), "Bambu Studio".into()),
            (Kind::Prusa, files[2].clone(), "PrusaSlicer".into()),
        ]
    );
}

#[test]
fn a_stored_slicer_path_is_offered_and_picked() {
    assert_eq!(
        stored_program(Some(r#"{"slicer_path":" D:/Orca/orca.exe ","orca_datadir":""}"#)),
        Some("D:/Orca/orca.exe".into())
    );
    assert_eq!(stored_program(Some(r#"{"slicer_path":""}"#)), None);
    assert_eq!(stored_program(Some("not json")), None);
    assert_eq!(stored_program(None), None);
    let orca = Install::at(join(Path::new("C:/Program Files"), "OrcaSlicer/orca-slicer.exe"));
    let custom = PathBuf::from("D:/Tools/Bambu Studio/bambu-studio.exe");
    let list = choices(vec![orca.clone()], Some(&custom));
    assert_eq!(list.len(), 2);
    assert_eq!((list[1].kind, list[1].label.as_str()), (Kind::Bambu, "Bambu Studio"));
    assert_eq!(pick(&list, Some(&custom)), Some(&list[1]));
    assert_eq!(pick(&list, Some(Path::new("D:/gone.exe"))), Some(&orca));
    assert_eq!(choices(vec![orca.clone()], Some(&orca.path)), [orca.clone()]);
    assert_eq!(pick(&[], None), None);
}

#[test]
fn the_dialog_choices_round_trip_through_slicer_json_keeping_other_keys() {
    let before = r#"{"orca_datadir":"D:/Orca/data","slicer_path":""}"#;
    assert_eq!(prefs(Some(before)), Prefs::default());
    let want = Prefs { program: Some("D:/Orca/orca.exe".into()), mesh: Refinement::High, include_hidden: true };
    let text = store_prefs(Some(before), &want).unwrap();
    assert_eq!(prefs(Some(&text)), want);
    assert_eq!(stored_datadir(Some(&text)), Some("D:/Orca/data".into()));
    assert_eq!(prefs(Some(r#"{"mesh":"custom"}"#)).mesh, Refinement::Medium);
    assert_eq!(store_prefs(Some("junk"), &want), None);
    assert_eq!(store_prefs(Some("[1]"), &want), None);
    assert_eq!(prefs(store_prefs(Some(" "), &want).as_deref()), want);
    assert_eq!(prefs(store_prefs(None, &want).as_deref()), want);
}

#[derive(Debug)]
struct FakeChild(u32, bool);

impl Started for FakeChild {
    fn alive(&mut self) -> bool {
        self.1
    }

    fn pid(&self) -> u32 {
        self.0
    }
}

#[test]
fn a_resend_of_the_same_file_focuses_the_slicer_it_started_while_open() {
    let mut s: Sessions<FakeChild> = Sessions::default();
    let (model, orca, bambu) = (Path::new("C:/s/Bracket.3mf"), Path::new("C:/orca.exe"), Path::new("C:/bambu.exe"));
    assert_eq!(s.next(model, orca), Next::Launch);
    s.started(model.into(), orca.into(), FakeChild(7, true));
    assert_eq!(s.next(model, orca), Next::Focus(7));
    assert_eq!(s.next(model, bambu), Next::Launch, "another slicer opens its own window");
    assert_eq!(s.next(Path::new("C:/s/Lid.3mf"), orca), Next::Launch);
    let mut s = Sessions::default();
    s.started(model.into(), orca.into(), FakeChild(8, false));
    assert_eq!(s.next(model, orca), Next::Launch, "a closed slicer is started again");
}

fn send(dir: &Path, doc: &str, name: &str) -> PathBuf {
    let staged = Staged::new(dir, Path::new(doc), name).unwrap();
    std::fs::write(&staged.path, b"sent").unwrap();
    staged.publish().unwrap()
}

#[test]
fn a_resend_writes_the_same_staged_file() {
    let dir = scratch("resend");
    let name = staging_name(" Bracket ", "3mf");
    let of = |document: &str| send(&dir, document, &name);
    let first = of("C:/a/Bracket.funda");
    std::fs::write(&first, b"v1").unwrap();
    let other = of("C:/b/Bracket.funda");
    assert!(first.exists() && other != first, "another document of the same name leaves it alone");
    assert_eq!(other.file_name(), first.file_name());
    assert_eq!(of("C:/a/Bracket.funda"), first);
}

#[test]
fn the_orca_datadir_is_stored_or_in_the_config_folder() {
    assert_eq!(stored_datadir(Some(r#"{"orca_datadir":" D:/Orca/data "}"#)), Some("D:/Orca/data".into()));
    assert_eq!(stored_datadir(Some(r#"{"orca_datadir":""}"#)), None);
    let config = PathBuf::from("C:/Users/x/AppData/Roaming");
    assert_eq!(datadir(None, Some(&config)), Some(config.join("OrcaSlicer")));
    assert_eq!(datadir(None, None), None);
    let dir = scratch("datadir");
    std::fs::write(dir.join(SETTINGS), r#"{"orca_datadir":"D:/Orca/data"}"#).unwrap();
    assert_eq!(datadir(Some(&dir), Some(&config)), Some("D:/Orca/data".into()));
}

#[test]
fn the_first_existing_absolute_file_is_the_program() {
    let dir = scratch("first");
    let real = dir.join("orca.exe");
    std::fs::write(&real, b"").unwrap();
    runnable(&real);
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
    assert_eq!(staging_name("Halterung für Rohr", "3mf"), "Halterung_für_Rohr.3mf");
    assert_ne!(staging_name("支架", "3mf"), staging_name("底座", "3mf"));
    for dev in ["con", "NUL", "Aux", "prn", "com1", "LPT9", "com¹"] {
        assert_eq!(staging_name(dev, "3mf"), format!("{dev}_.3mf"));
    }
    assert_eq!(staging_name("com10", "3mf"), "com10.3mf");
    assert_eq!(staging_name("console", "3mf"), "console.3mf");
}

#[test]
fn a_stored_path_to_a_script_or_document_is_not_started() {
    let dir = scratch("script");
    let mut list = Vec::new();
    for name in ["orca.bat", "orca.cmd", "orca.ps1", "part.3mf"] {
        let p = dir.join(name);
        std::fs::write(&p, b"").unwrap();
        list.push(p);
    }
    #[cfg(windows)]
    assert_eq!(first_program(&list), None);
    let plain = dir.join("orca-slicer");
    std::fs::write(&plain, b"").unwrap();
    #[cfg(unix)]
    assert_eq!(first_program(std::slice::from_ref(&plain)), None, "not marked executable");
    runnable(&plain);
    #[cfg(unix)]
    assert_eq!(first_program(std::slice::from_ref(&plain)), Some(&plain));
    #[cfg(windows)]
    assert_eq!(first_program(std::slice::from_ref(&plain)), None, "no .exe");
}

#[test]
fn the_export_reuses_its_name_and_sweeps_old_ones() {
    let dir = scratch("staging").join("staging");
    let of = |document: &str| send(&dir, document, "Bracket.3mf");
    let first = of("a");
    std::fs::write(&first, b"old").unwrap();
    let incomplete = Staged::new(&dir, Path::new("a"), "Bracket.3mf").unwrap();
    std::fs::write(&incomplete.path, b"partial").unwrap();
    drop(incomplete);
    assert_eq!(std::fs::read(&first).unwrap(), b"old");
    assert_eq!(of("a"), first);
    assert_eq!(std::fs::read(&first).unwrap(), b"sent");

    let stale = of("b");
    let fresh = of("c");
    let loose = dir.join("Other.3mf");
    for p in [&stale, &fresh, &loose] {
        std::fs::write(p, b"x").unwrap();
    }
    let long_ago = std::time::SystemTime::now() - KEEP - std::time::Duration::from_secs(60);
    for p in [&stale, &loose] {
        std::fs::File::options().write(true).open(p).unwrap().set_modified(long_ago).unwrap();
    }
    of("a");
    assert!(!stale.exists() && !loose.exists() && fresh.exists());
}

#[cfg(windows)]
#[test]
fn an_export_a_slicer_holds_open_gets_a_numbered_name() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let dir = scratch("held");
    let held = send(&dir, "a", "Bracket.3mf");
    std::fs::write(&held, b"x").unwrap();
    let _open = std::fs::File::options().read(true).share_mode(0).open(&held).unwrap();
    let next = send(&dir, "a", "Bracket.3mf");
    assert_eq!(next, held.with_file_name("Bracket-2.3mf"));
}
