//! Send to slicer, slicer.ts and the native plugin_launch of FundaCAD 1: the OrcaSlicer, Bambu Studio and PrusaSlicer
//! installs found on this machine, or the program `slicer.json` in the plugin's folder names, started on the model
//! with no shell between, each argument passed as one. A second send of the same file finds the slicer it started
//! still open and brings it forward instead of opening another window.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use fundacad_client::transfer::export::Refinement;
use serde_json::Value;

#[cfg(test)]
#[path = "slicer_tests.rs"]
mod tests;

pub const SETTINGS: &str = "slicer.json";

/// Where programs usually live on this machine, as plugin_system_dirs reported them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemDirs {
    pub os: &'static str,
    pub home: Option<PathBuf>,
    /// Per-user installs: %LOCALAPPDATA%, and the settings folder elsewhere.
    pub local_data: Option<PathBuf>,
    /// System-wide install roots, most likely first.
    pub programs: Vec<PathBuf>,
}

impl SystemDirs {
    pub fn here() -> SystemDirs {
        let os = std::env::consts::OS;
        let programs = match os {
            "windows" => ["ProgramFiles", "ProgramFiles(x86)"]
                .iter()
                .filter_map(|k| std::env::var_os(k).map(PathBuf::from))
                .collect(),
            "macos" => vec!["/Applications".into()],
            _ => vec!["/usr/bin".into(), "/usr/local/bin".into()],
        };
        SystemDirs { os, home: dirs::home_dir(), local_data: dirs::data_local_dir(), programs }
    }
}

fn join(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, part| p.join(part))
}

/// The slicers that open the Orca project 3MF: Orca itself and the two it grew from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Orca,
    Bambu,
    Prusa,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Orca, Kind::Bambu, Kind::Prusa];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Orca => "OrcaSlicer",
            Kind::Bambu => "Bambu Studio",
            Kind::Prusa => "PrusaSlicer",
        }
    }

    fn token(self) -> &'static str {
        match self {
            Kind::Orca => "orca",
            Kind::Bambu => "bambustudio",
            Kind::Prusa => "prusaslicer",
        }
    }

    fn windows_exe(self) -> &'static str {
        match self {
            Kind::Orca => "orca-slicer.exe",
            Kind::Bambu => "bambu-studio.exe",
            Kind::Prusa => "prusa-slicer.exe",
        }
    }

    fn mac_binary(self) -> &'static str {
        match self {
            Kind::Orca => "OrcaSlicer",
            Kind::Bambu => "BambuStudio",
            Kind::Prusa => "PrusaSlicer",
        }
    }

    /// The packaged binaries and the Flatpak ids, Orca's newer id first.
    fn linux_names(self) -> &'static [&'static str] {
        match self {
            Kind::Orca => &["orca-slicer", "io.github.orcaslicer.OrcaSlicer", "io.github.softfever.OrcaSlicer"],
            Kind::Bambu => &["bambu-studio", "com.bambulab.BambuStudio"],
            Kind::Prusa => &["prusa-slicer", "com.prusa3d.PrusaSlicer"],
        }
    }

    /// The slicer a file or folder name belongs to, ignoring case, spaces and dashes.
    pub fn named(name: &str) -> Option<Kind> {
        let squashed: String =
            name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
        Kind::ALL.into_iter().find(|k| squashed.contains(k.token()))
    }

    /// Only Orca reads the machine preset FundaCAD flattens from Orca's own data folder.
    pub fn takes_orca_presets(self) -> bool {
        self == Kind::Orca
    }
}

/// One slicer on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    pub kind: Kind,
    pub path: PathBuf,
    /// The install's own name, `PrusaSlicer+BOSS` or an AppImage's version beside the plain one.
    pub label: String,
}

impl Install {
    pub fn at(path: PathBuf) -> Install {
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let file = name(&path);
        let bundle = path.ancestors().find(|a| a.extension().is_some_and(|e| e == "app"));
        let folder = path.parent().map(name).filter(|f| Kind::named(f).is_some());
        let label = if let Some(b) = bundle {
            b.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        } else if file.to_ascii_lowercase().ends_with(".appimage") {
            file[..file.len() - ".appimage".len()].to_owned()
        } else if file.to_ascii_lowercase().ends_with(".exe") && folder.is_some() {
            folder.unwrap_or_default()
        } else {
            String::new()
        };
        let kind = Kind::named(&label).or_else(|| Kind::named(&file)).unwrap_or(Kind::Orca);
        let label = if label.is_empty() { kind.label().to_owned() } else { label };
        Install { kind, path, label }
    }
}

/// What detection asks of the disk, so the tests can lay out a machine.
pub trait Probe {
    fn is_file(&self, p: &Path) -> bool;
    fn list(&self, dir: &Path) -> Vec<String>;
}

pub struct Disk;

impl Probe for Disk {
    fn is_file(&self, p: &Path) -> bool {
        p.is_file()
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

/// Every OrcaSlicer, Bambu Studio and PrusaSlicer install found, Orca first, each kind in the order its places are
/// usually tried.
pub fn detect(dirs: &SystemDirs, disk: &dyn Probe) -> Vec<Install> {
    let mut found: Vec<PathBuf> = Vec::new();
    for kind in Kind::ALL {
        for path in places(dirs, disk, kind) {
            if disk.is_file(&path) && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found.into_iter().map(Install::at).collect()
}

fn places(dirs: &SystemDirs, disk: &dyn Probe, kind: Kind) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let matching =
        |dir: &Path| -> Vec<String> { disk.list(dir).into_iter().filter(|n| Kind::named(n) == Some(kind)).collect() };
    let home = |rel: &str| dirs.home.as_ref().map(|h| join(h, rel));
    match dirs.os {
        "windows" => {
            let mut roots: Vec<PathBuf> = dirs.programs.iter().take(1).cloned().collect();
            roots.extend(dirs.local_data.as_ref().map(|l| l.join("Programs")));
            roots.extend(dirs.programs.iter().skip(1).cloned());
            for root in roots {
                if kind == Kind::Prusa {
                    out.push(join(&root, "Prusa3D/PrusaSlicer/prusa-slicer.exe"));
                }
                out.extend(matching(&root).into_iter().map(|n| root.join(n).join(kind.windows_exe())));
            }
        }
        "macos" => {
            for root in [Some(PathBuf::from("/Applications")), home("Applications")].into_iter().flatten() {
                let bundles = matching(&root).into_iter().filter(|n| n.ends_with(".app"));
                out.extend(bundles.map(|b| join(&root.join(b), "Contents/MacOS").join(kind.mac_binary())));
            }
        }
        _ => {
            let bins = [
                Some(PathBuf::from("/usr/bin")),
                Some(PathBuf::from("/usr/local/bin")),
                home(".local/bin"),
                Some(PathBuf::from("/var/lib/flatpak/exports/bin")),
                home(".local/share/flatpak/exports/bin"),
            ];
            for bin in bins.iter().flatten() {
                out.extend(kind.linux_names().iter().map(|n| bin.join(n)));
            }
            for dir in [home("Applications"), home(".local/bin")].into_iter().flatten() {
                let images = matching(&dir).into_iter().filter(|n| n.to_ascii_lowercase().ends_with(".appimage"));
                out.extend(images.map(|n| dir.join(n)));
            }
        }
    }
    out
}

/// The program `slicer.json` names, FundaCAD 1's `{ slicer_path, orca_datadir }`.
pub fn stored_program(text: Option<&str>) -> Option<PathBuf> {
    let v: Value = serde_json::from_str(text?).ok()?;
    v.get("slicer_path").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// OrcaSlicer's data folder `slicer.json` names.
pub fn stored_datadir(text: Option<&str>) -> Option<PathBuf> {
    let v: Value = serde_json::from_str(text?).ok()?;
    v.get("orca_datadir").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Where OrcaSlicer keeps its presets: the stored folder, else OrcaSlicer in the per-user settings folder.
pub fn datadir(plugin_dir: Option<&Path>, config: Option<&Path>) -> Option<PathBuf> {
    let text = plugin_dir.and_then(|d| std::fs::read_to_string(d.join(SETTINGS)).ok());
    stored_datadir(text.as_deref()).or_else(|| config.map(|c| c.join("OrcaSlicer")))
}

/// The slicers the dialog offers: the ones found, then the stored program when it is none of them.
pub fn choices(found: Vec<Install>, stored: Option<&Path>) -> Vec<Install> {
    let mut out = found;
    if let Some(p) = stored.filter(|p| !out.iter().any(|i| i.path == *p)) {
        out.push(Install::at(p.to_path_buf()));
    }
    out
}

/// The slicer a send uses: the stored one while it is still offered, else the first found.
pub fn pick<'a>(choices: &'a [Install], stored: Option<&Path>) -> Option<&'a Install> {
    stored.and_then(|s| choices.iter().find(|i| i.path == s)).or_else(|| choices.first())
}

/// What the Send to slicer dialog remembers in `slicer.json` beside FundaCAD 1's keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub program: Option<PathBuf>,
    pub mesh: Refinement,
    pub include_hidden: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs { program: None, mesh: Refinement::Medium, include_hidden: false }
    }
}

pub const MESHES: [Refinement; 3] = [Refinement::Low, Refinement::Medium, Refinement::High];

pub fn prefs(text: Option<&str>) -> Prefs {
    let d = Prefs::default();
    let Some(Ok(Value::Object(v))) = text.map(serde_json::from_str::<Value>) else { return d };
    let mesh = v.get("mesh").and_then(Value::as_str);
    Prefs {
        program: stored_program(text),
        mesh: MESHES.into_iter().find(|r| Some(r.value()) == mesh).unwrap_or(d.mesh),
        include_hidden: v.get("include_hidden") == Some(&Value::Bool(true)),
    }
}

/// `text` with `p` written over it, every other key kept, or `None` when `text` is not a JSON object, so a hand
/// edited file with a typo keeps its other keys.
pub fn store_prefs(text: Option<&str>, p: &Prefs) -> Option<String> {
    let mut v = match text.filter(|t| !t.trim().is_empty()).map(serde_json::from_str::<Value>) {
        None => serde_json::Map::new(),
        Some(Ok(Value::Object(m))) => m,
        Some(_) => return None,
    };
    let path = p.program.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    v.insert("slicer_path".into(), Value::String(path));
    v.insert("mesh".into(), Value::String(p.mesh.value().into()));
    v.insert("include_hidden".into(), Value::Bool(p.include_hidden));
    serde_json::to_string_pretty(&Value::Object(v)).ok()
}

/// The first candidate that is an absolute path to an existing program. FundaCAD 1 asked before starting any file,
/// FundaCAD 2 does not ask, so it only starts a native executable: a script or document named in `slicer.json` would
/// run through a shell or its file association.
pub fn first_program(candidates: &[PathBuf]) -> Option<&PathBuf> {
    candidates.iter().find(|p| p.is_absolute() && p.is_file() && executable(p))
}

#[cfg(windows)]
fn executable(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

#[cfg(unix)]
fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(any(windows, unix)))]
fn executable(_: &Path) -> bool {
    true
}

/// A file name for the model the slicer opens, its stem cut to letters, digits, `_` and `-`.
pub fn staging_name(stem: &str, ext: &str) -> String {
    let mut safe: String = stem
        .trim()
        .chars()
        .take(80)
        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if safe.is_empty() {
        safe = "part".into();
    }
    if reserved(&safe) {
        safe.push('_');
    }
    format!("{safe}.{ext}")
}

/// Windows device names, which open the device whatever the extension.
fn reserved(stem: &str) -> bool {
    let s = stem.to_ascii_lowercase();
    if matches!(s.as_str(), "con" | "prn" | "aux" | "nul") {
        return true;
    }
    let mut c = s.chars();
    let head: String = c.by_ref().take(3).collect();
    matches!(head.as_str(), "com" | "lpt") && matches!((c.next(), c.next()), (Some('1'..='9' | '¹' | '²' | '³'), None))
}

/// Exports older than this are swept on the next export, the slicer has long since read them.
pub const KEEP: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Keep the reload file intact until the person accepts an incomplete export.
#[derive(Debug, PartialEq)]
pub struct Staged {
    pub path: PathBuf,
    target: PathBuf,
}

impl Staged {
    pub fn new(staging: &Path, document: &Path, name: &str) -> std::io::Result<Self> {
        sweep(staging, KEEP);
        let dir = staging.join(&crate::home::thumbs::key(document)[..16]);
        std::fs::create_dir_all(&dir)?;
        let id = getrandom::u64().map_err(|e| std::io::Error::other(e.to_string()))?;
        let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
        Ok(Self { path: dir.join(format!(".{id:x}.{ext}")), target: dir.join(name) })
    }

    pub fn publish(self) -> std::io::Result<PathBuf> {
        let stem = self.target.file_stem().unwrap_or_default().to_string_lossy();
        let ext = self.target.extension().unwrap_or_default().to_string_lossy();
        let mut to = self.target.clone();
        for n in 2..=100 {
            match std::fs::rename(&self.path, &to) {
                Ok(()) => return Ok(to),
                Err(_) if to.is_file() => to = self.target.with_file_name(format!("{stem}-{n}.{ext}")),
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::other(format!("every name for {} is in use", self.target.display())))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub async fn accepted(missing: &[(Option<String>, String)], cx: &mut gpui::AsyncApp) -> bool {
    use crate::i18n::{t, tr};
    use crate::overlay::{self, Choice};
    let Some((_, first)) = missing.iter().find(|(id, msg)| id.is_some() || !msg.starts_with("export is very dense ("))
    else {
        return true;
    };
    let first = crate::viewport::refusal::plain(first);
    let asked = cx.update(|cx| {
        let window = cx.active_window().or_else(|| cx.windows().first().copied())?;
        let question = tr!("export.incompleteSend", first = &first);
        let choices = vec![
            Choice::primary(t("common.cancel")).icon("close"),
            Choice::danger(t("printing.orca.go")).icon("export"),
        ];
        window.update(cx, |_, w, cx| overlay::confirm_held(w, cx, question, choices)).ok()
    });
    let Some(asked) = asked else { return false };
    asked.recv().await.ok().flatten() == Some(1)
}

/// Removes the files in `dir` and its folders last written more than `age` ago, and the folders that leaves empty.
pub fn sweep(dir: &Path, age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        let old = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > age);
        if meta.is_dir() {
            sweep(&e.path(), age);
            // A young one may wait for the export that is being written into it.
            if old {
                let _ = std::fs::remove_dir(e.path());
            }
        } else if old && meta.is_file() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn command(program: &Path, model: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg(model);
    c
}

/// Starts the first program that exists on `model`, or says why none started.
pub fn launch(programs: &[PathBuf], model: &Path) -> Result<(PathBuf, Child), String> {
    if cfg!(target_os = "ios") {
        return Err(crate::i18n::t("plugins.program.notHere"));
    }
    let Some(bin) = first_program(programs) else {
        return Err(match programs.first() {
            Some(p) => format!("no program found at {}", p.display()),
            None => "no program was named".into(),
        });
    };
    let child = command(bin, model).spawn().map_err(|e| format!("failed to start {}: {e}", bin.display()))?;
    Ok((bin.clone(), child))
}

/// A slicer this run started, as the re-send check needs it.
pub trait Started {
    fn alive(&mut self) -> bool;
    fn pid(&self) -> u32;
}

impl Started for Child {
    fn alive(&mut self) -> bool {
        matches!(self.try_wait(), Ok(None))
    }

    fn pid(&self) -> u32 {
        self.id()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Launch,
    /// The slicer started on this file is still open, its process id.
    Focus(u32),
}

/// The slicers this run started, by the file each opened.
pub struct Sessions<C = Child> {
    open: Vec<(PathBuf, PathBuf, C)>,
}

impl<C> Default for Sessions<C> {
    fn default() -> Self {
        Sessions { open: Vec::new() }
    }
}

impl<C: Started> Sessions<C> {
    /// What sending `model` to `program` does now, the slicers closed since forgotten.
    pub fn next(&mut self, model: &Path, program: &Path) -> Next {
        self.open.retain_mut(|(_, _, c)| c.alive());
        match self.open.iter().find(|(m, p, _)| m == model && p == program) {
            Some((_, _, c)) => Next::Focus(c.pid()),
            None => Next::Launch,
        }
    }

    pub fn started(&mut self, model: PathBuf, program: PathBuf, child: C) {
        self.open.push((model, program, child));
    }

    /// How many run, as of the last `next`.
    pub fn count(&self) -> usize {
        self.open.len()
    }
}

/// Brings the slicer's window forward, false when this system offers no way to.
pub fn focus(pid: u32, program: &Path) -> bool {
    focus_window(pid, program)
}

#[cfg(windows)]
fn focus_window(pid: u32, _: &Path) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
        GW_OWNER, SW_RESTORE,
    };
    struct Hunt {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Hunt` below, alive for the whole EnumWindows call.
        let hunt = unsafe { &mut *(data.0 as *mut Hunt) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        let top = unsafe { GetWindow(hwnd, GW_OWNER) }.map_or(true, |o| o.is_invalid());
        if owner == hunt.pid && top && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            hunt.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut hunt = Hunt { pid, found: None };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut hunt as *mut Hunt as isize)) };
    let Some(hwnd) = hunt.found else { return false };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

#[cfg(target_os = "macos")]
fn focus_window(_: u32, program: &Path) -> bool {
    let Some(bundle) = program.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")) else { return false };
    Command::new("open").arg("-a").arg(bundle).spawn().is_ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn focus_window(_: u32, _: &Path) -> bool {
    false
}
