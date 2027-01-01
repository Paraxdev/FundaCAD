//! Installing an update in place: which kind of install this is, the download checked against its signature, the
//! files swapped and the app started again. deb, rpm, Flatpak and an unpacked zip do not update themselves.

#[cfg(test)]
#[path = "update_install_tests.rs"]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::update::{Asset, Net};
use super::update_sig::{Expect, PublicKey};

/// Set on the app an update starts: the process id it waits on before it claims the single instance.
pub const WAIT_ENV: &str = "FUNDA_UPDATE_WAIT_PID";
const OLD: &str = "old";
/// Each download gets its own folder named so, the process id and a time after it, and only those are ever removed.
const RUN_PREFIX: &str = "fc2-update-";
/// The programs the Windows installer writes, renamed aside first since a running exe cannot be overwritten.
const SETUP_FILES: [&str; 3] = ["fundacad-app.exe", "fundacad-engine.exe", "fundacad-mcp.exe"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The NSIS per user install, `dir` holding uninstall.exe.
    Setup {
        dir: PathBuf,
    },
    /// The one file portable exe.
    Portable {
        exe: PathBuf,
    },
    AppImage {
        path: PathBuf,
    },
    /// `bundle` is the .app folder.
    MacApp {
        bundle: PathBuf,
    },
    /// An APK signed with the key of the releases, `code` its version code. Android installs it, see update_android.
    Android {
        code: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manual {
    /// deb or rpm, the package manager updates it.
    Package,
    Flatpak,
    /// A zip or a folder built by hand.
    Folder,
    /// An APK with a key of its own, over which Android takes none of the releases.
    Apk,
}

/// The SHA-256 of the certificate every released APK is signed with.
const RELEASE_CERT: &str = include_str!("../../../../packaging/fc2/android/release-cert.sha256");

/// What [`detect_from`] looks at, so tests can pose as any install.
pub struct Probe {
    pub os: &'static str,
    pub exe: PathBuf,
    pub portable: bool,
    pub appimage: Option<OsString>,
    pub flatpak: bool,
    pub uninstaller: bool,
    /// The version code of the installed APK and the SHA-256 of its certificate.
    pub apk: Option<(u64, String)>,
}

impl Probe {
    pub fn here() -> Option<Probe> {
        let exe = std::env::current_exe().ok()?;
        let uninstaller = exe.parent().is_some_and(|d| d.join("uninstall.exe").is_file());
        Some(Probe {
            os: std::env::consts::OS,
            exe,
            portable: cfg!(feature = "portable"),
            appimage: std::env::var_os("APPIMAGE"),
            flatpak: std::env::var_os("FLATPAK_ID").is_some(),
            uninstaller,
            #[cfg(target_os = "android")]
            apk: gpui_android::installer::own(),
            #[cfg(not(target_os = "android"))]
            apk: None,
        })
    }
}

pub fn detect_from(p: &Probe) -> Result<Target, Manual> {
    match p.os {
        "windows" if p.portable => Ok(Target::Portable { exe: p.exe.clone() }),
        "windows" if p.uninstaller => Ok(Target::Setup { dir: p.exe.parent().ok_or(Manual::Folder)?.to_path_buf() }),
        "linux" if p.flatpak => Err(Manual::Flatpak),
        "linux" => match p.appimage.as_ref().filter(|a| !a.is_empty()) {
            Some(a) => Ok(Target::AppImage { path: PathBuf::from(a) }),
            None if p.exe.starts_with("/usr") || p.exe.starts_with("/opt") => Err(Manual::Package),
            None => Err(Manual::Folder),
        },
        "macos" => {
            let bundle = p.exe.parent().and_then(Path::parent).and_then(Path::parent);
            match bundle.filter(|b| b.extension().is_some_and(|e| e == "app")) {
                Some(b) => Ok(Target::MacApp { bundle: b.to_path_buf() }),
                None => Err(Manual::Folder),
            }
        }
        "android" => match &p.apk {
            Some((code, cert)) if cert == RELEASE_CERT.trim() => Ok(Target::Android { code: *code }),
            _ => Err(Manual::Apk),
        },
        _ => Err(Manual::Folder),
    }
}

#[cfg(test)]
thread_local! {
    /// What [`detect`] says on this thread, for tests of an install this is not.
    pub(crate) static POSE: std::cell::RefCell<Option<Target>> = const { std::cell::RefCell::new(None) };
}

/// Worked out once, the Updates page asks on every frame.
pub fn detect() -> Result<Target, Manual> {
    #[cfg(test)]
    if let Some(target) = POSE.with_borrow(Clone::clone) {
        return Ok(target);
    }
    static HERE: OnceLock<Result<Target, Manual>> = OnceLock::new();
    HERE.get_or_init(|| Probe::here().map_or(Err(Manual::Folder), |p| detect_from(&p))).clone()
}

/// This install's key in latest.json's `platforms`. FundaCAD 1's keys are `windows-x86_64` and the like, these carry
/// an `fc2-` prefix and the kind of file so neither app ever takes the other's.
pub fn platform_key(target: &Target, os: &str, arch: &str) -> String {
    let os = if os == "macos" { "darwin" } else { os };
    let kind = match target {
        Target::Setup { .. } => "setup",
        Target::Portable { .. } => "portable",
        Target::AppImage { .. } => "appimage",
        Target::MacApp { .. } => "app",
        Target::Android { .. } => "apk",
    };
    format!("fc2-{os}-{arch}-{kind}")
}

pub fn this_platform_key() -> Option<String> {
    detect().ok().map(|t| platform_key(&t, std::env::consts::OS, std::env::consts::ARCH))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    Download(String),
    /// The file came, but its signature does not check out, so it was deleted.
    Unverified(String),
}

/// The last part of the url, kept to safe characters so it cannot leave `dir`.
pub fn file_name(url: &str) -> String {
    let last = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect::<String>();
    let clean = clean.trim_start_matches('.');
    if clean.is_empty() {
        "fundacad-update".into()
    } else {
        clean.to_string()
    }
}

/// The url's last part as the signer saw the file, which the signature's trusted comment has to name.
pub fn url_file(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default()
}

/// What a download of `asset` for `version` has to be signed as.
pub fn expect<'a>(asset: &'a Asset, version: &'a str) -> Expect<'a> {
    Expect { file: url_file(&asset.url), version }
}

/// A new folder under `base` that only this download uses.
pub fn run_dir(base: &Path) -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = base.join(format!("{RUN_PREFIX}{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Downloads `asset` into a folder of its own under `base` and checks its signature, deleting it when it does not
/// match.
pub fn fetch_verified(
    net: &dyn Net,
    asset: &Asset,
    version: &str,
    key: &PublicKey,
    base: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, Fail> {
    let dir = run_dir(base).map_err(Fail::Download)?;
    let path = dir.join(file_name(&asset.url));
    let part = dir.join("download.part");
    let dropped = |fail| {
        let _ = std::fs::remove_dir_all(&dir);
        Err(fail)
    };
    if let Err(e) = net.download(&asset.url, &part, progress) {
        return dropped(Fail::Download(e));
    }
    let got = std::fs::metadata(&part).map_or(0, |m| m.len());
    if let Some(size) = asset.size.filter(|size| *size != got) {
        return dropped(Fail::Download(format!("the file has {got} bytes, not {size}")));
    }
    if let Err(e) = super::update_sig::verify_file(key, &asset.signature, &expect(asset, version), &part) {
        return dropped(Fail::Unverified(e));
    }
    if let Err(e) = std::fs::rename(&part, &path) {
        return dropped(Fail::Download(e.to_string()));
    }
    Ok(path)
}

pub fn download_dir() -> PathBuf {
    match crate::settings::config_dir() {
        Some(dir) => dir.join("updates"),
        None => std::env::temp_dir().join("fundacad-updates"),
    }
}

/// A copy of `file` in a folder of its own, checked again, so what runs or is swapped in is what was verified even
/// if the download folder was touched since.
fn private_copy(file: &Path, check: &dyn Fn(&Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let dir = run_dir(file.parent().ok_or("the update has no folder")?)?;
    let copy = dir.join(file.file_name().unwrap_or_default());
    std::fs::copy(file, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
    check(&copy)?;
    Ok(copy)
}

fn aside(p: &Path) -> PathBuf {
    let mut name = p.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{OLD}"));
    p.with_file_name(name)
}

trait InstallDir {
    fn install_dir(&mut self, dir: &Path) -> &mut Self;
}

impl InstallDir for Command {
    /// NSIS wants /D last and unquoted, spaces and all, which the usual quoting of arguments would break.
    fn install_dir(&mut self, dir: &Path) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.raw_arg(format!("/D={}", dir.display()))
        }
        #[cfg(not(windows))]
        {
            let mut d = OsString::from("/D=");
            d.push(dir);
            self.arg(d)
        }
    }
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Swaps the verified `file` in, `check` verifying each copy again right before it is used. Returns the program to
/// start. On an error what was there before is put back.
pub fn apply(target: &Target, file: &Path, check: &dyn Fn(&Path) -> Result<(), String>) -> Result<PathBuf, String> {
    match target {
        Target::Setup { dir } => {
            let setup = private_copy(file, check)?;
            let moved: Vec<(PathBuf, PathBuf)> = SETUP_FILES
                .iter()
                .map(|n| dir.join(n))
                .filter(|p| p.is_file())
                .filter_map(|p| {
                    let old = aside(&p);
                    let _ = std::fs::remove_file(&old);
                    std::fs::rename(&p, &old).ok().map(|()| (p, old))
                })
                .collect();
            let put_back = || {
                for (p, old) in &moved {
                    let _ = std::fs::remove_file(p);
                    let _ = std::fs::rename(old, p);
                }
            };
            let ran = hidden(Command::new(&setup).arg("/S")).install_dir(dir).status();
            match ran {
                Ok(s) if s.success() && dir.join(SETUP_FILES[0]).is_file() => Ok(dir.join(SETUP_FILES[0])),
                Ok(s) => {
                    put_back();
                    Err(format!("the installer stopped with {s}"))
                }
                Err(e) => {
                    put_back();
                    Err(format!("the installer could not start: {e}"))
                }
            }
        }
        Target::Portable { exe } => {
            swap(exe, file, check)?;
            Ok(exe.clone())
        }
        Target::AppImage { path } => {
            swap(path, file, check)?;
            Ok(path.clone())
        }
        Target::MacApp { bundle } => {
            let parent = bundle.parent().ok_or("the app has no folder")?;
            let file = private_copy(file, check)?;
            let unpack = parent.join(".fundacad-update");
            let _ = std::fs::remove_dir_all(&unpack);
            std::fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
            let ok = Command::new("tar").arg("-xzf").arg(&file).arg("-C").arg(&unpack).status();
            let new_app = std::fs::read_dir(&unpack).ok().and_then(|mut d| {
                d.find_map(|e| e.ok().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "app")))
            });
            let result = match (ok, new_app) {
                (Ok(s), Some(app)) if s.success() => swap_dir(bundle, &app),
                (Ok(s), _) if s.success() => Err("the update holds no app".into()),
                (Ok(s), _) => Err(format!("tar stopped with {s}")),
                (Err(e), _) => Err(format!("tar could not start: {e}")),
            };
            let _ = std::fs::remove_dir_all(&unpack);
            result?;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            Ok(bundle.join("Contents/MacOS").join(exe.file_name().unwrap_or_default()))
        }
        Target::Android { .. } => Err("only Android installs an app".into()),
    }
}

/// Puts `new` where `at` is, `at` kept beside as .old until the next start, since a running file can be renamed but
/// not overwritten on Windows.
fn swap(at: &Path, new: &Path, check: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let staged = at.with_extension("new");
    let _ = std::fs::remove_file(&staged);
    std::fs::copy(new, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    if let Err(e) = check(&staged) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    let old = aside(at);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(at, &old).map_err(|e| format!("{}: {e}", at.display()))?;
    if let Err(e) = std::fs::rename(&staged, at) {
        let _ = std::fs::rename(&old, at);
        let _ = std::fs::remove_file(&staged);
        return Err(format!("{}: {e}", at.display()));
    }
    Ok(())
}

fn swap_dir(at: &Path, new: &Path) -> Result<(), String> {
    let old = aside(at);
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(at, &old).map_err(|e| format!("{}: {e}", at.display()))?;
    if let Err(e) = std::fs::rename(new, at) {
        let _ = std::fs::rename(&old, at);
        return Err(format!("{}: {e}", at.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Starts `program`, which waits for this process to end before it takes over.
pub fn relaunch(program: &Path) -> Result<(), String> {
    Command::new(program)
        .env(WAIT_ENV, std::process::id().to_string())
        .env_remove(crate::safe_mode::ENV)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", program.display()))
}

/// The first thing a relaunched app does: wait for the one that updated it to quit, so its single instance goes too.
pub fn wait_for_previous() {
    let Some(pid) = std::env::var(WAIT_ENV).ok().and_then(|v| v.parse::<u32>().ok()) else { return };
    std::env::remove_var(WAIT_ENV);
    let until = Instant::now() + Duration::from_secs(20);
    while alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    // SAFETY: plain handle calls, the handle is closed before returning.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        let _ = CloseHandle(h);
        running
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

#[cfg(not(any(windows, unix)))]
fn alive(_pid: u32) -> bool {
    false
}

/// What the last update left: the programs set aside, and the downloaded file unless it is `keep`.
pub fn clean_leftovers(keep: Option<&Path>) {
    let set_aside: Vec<PathBuf> = match detect() {
        Ok(Target::Setup { dir }) => SETUP_FILES.iter().map(|n| aside(&dir.join(n))).collect(),
        Ok(Target::Portable { exe }) => vec![aside(&exe)],
        Ok(Target::AppImage { path }) => vec![aside(&path)],
        _ => Vec::new(),
    };
    for p in set_aside {
        let _ = std::fs::remove_file(p);
    }
    clean_runs(&download_dir(), keep);
}

/// Removes the download folders earlier runs left in `base`, never anything else and never this run's own or the one
/// `keep` is in.
pub fn clean_runs(base: &Path, keep: Option<&Path>) {
    let mine = format!("{RUN_PREFIX}{}-", std::process::id());
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for e in entries.flatten() {
        if keep.is_some_and(|k| k.starts_with(e.path())) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(RUN_PREFIX) && !name.starts_with(&mine) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
