use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::*;

/// A program of our own in `dir` that writes the arguments it got beside itself.
pub fn stand_in(dir: &Path, name: &str) -> PathBuf {
    static EXE: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = EXE.get_or_init(|| {
        let at = std::env::temp_dir().join(format!("fc2-stand-in-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        let source = r#"fn main() {
            let me = std::env::current_exe().unwrap();
            let args: Vec<String> = std::env::args().skip(1).collect();
            std::fs::write(me.with_extension("tmp"), args.join("\n")).unwrap();
            std::fs::rename(me.with_extension("tmp"), me.with_extension("args")).unwrap();
        }"#;
        std::fs::write(at.join("main.rs"), source).unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let exe = at.join(format!("main{}", std::env::consts::EXE_SUFFIX));
        let built = Command::new(rustc).current_dir(&at).arg("main.rs").arg("-o").arg(&exe).status().unwrap();
        assert!(built.success());
        let bytes = std::fs::read(&exe).unwrap();
        let _ = std::fs::remove_dir_all(at);
        bytes
    });
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&path, bytes).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    path
}

/// The arguments the stand in at `path` was started with, once it has run.
pub fn started_with(path: &Path) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(20);
    let args = path.with_extension("args");
    while !args.is_file() {
        assert!(Instant::now() < until, "{} was not started", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::read_to_string(args).unwrap().lines().map(str::to_owned).collect()
}

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fc2-programs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn arguments_arrive_as_they_were_given_with_no_shell_between() {
    let dir = folder("args");
    let exe = stand_in(&dir, "my tool");
    let args = ["C:/a b/Plate & Co.3mf", "\"; calc", "%PATH% $HOME", "--x=1"].map(str::to_owned);
    assert_eq!(start(&exe, &args, false, &mut slicer::Sessions::default()), Ok((true, false)));
    assert_eq!(started_with(&exe), args);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shells_scripts_and_the_systems_own_programs_are_never_started() {
    let dir = folder("runners");
    for name in ["cmd", "python3.12", "PowerShell"] {
        let exe = stand_in(&dir, name);
        assert!(check(&exe).unwrap_err().contains("runs other programs"), "{name}");
    }
    let script = dir.join("tool.bat");
    std::fs::write(&script, "echo").unwrap();
    for bad in [script, dir.clone(), dir.join("gone.exe"), PathBuf::from("tool.exe")] {
        assert!(check(&bad).is_err(), "{}", bad.display());
    }
    #[cfg(windows)]
    {
        let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        assert!(check(&root.join("System32").join("where.exe")).is_err());
    }
    assert_eq!(check(&stand_in(&dir, "slicer")), Ok(()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_program_is_named_to_the_plugin_without_its_path() {
    let dir = folder("list");
    let (found, gone) = (stand_in(&dir, "found"), dir.join("gone.exe"));
    let own = stand_in(&dir, "own");
    let mut ledger = Ledger::default();
    ledger.set(PROGRAM, &own.to_string_lossy(), true);
    ledger.set(PROGRAM, &gone.to_string_lossy(), true);
    let list = list(&mut ledger, vec![found.clone()]);
    assert_eq!(
        list,
        json!([
            {"id": id_of(&found), "label": "found", "kind": "program", "allowed": null},
            {"id": id_of(&own), "label": "own", "kind": "program", "allowed": true},
        ])
    );
    assert_eq!(ledger.programs.get(&id_of(&own)), Some(&own));
    let _ = std::fs::remove_dir_all(dir);
}
