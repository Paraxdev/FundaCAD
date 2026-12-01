//! FundaCAD 1's print_presets: the active OrcaSlicer machine preset flattened along its `inherits` chain as Orca does,
//! with a compatible process and filament.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[cfg(test)]
#[path = "presets_tests.rs"]
mod tests;

/// Preset fields that are per file metadata, not effective config, dropped after the inherits chain is merged.
const META_KEYS: [&str; 10] = [
    "inherits",
    "from",
    "name",
    "setting_id",
    "filament_id",
    "renamed_from",
    "is_custom_defined",
    "version",
    "upward_compatible_machine",
    "instantiation",
];

/// Keys in the order a Python dict keeps them: setting an existing key leaves it in place.
struct Ordered<T> {
    items: Vec<(String, T)>,
    pos: HashMap<String, usize>,
}

impl<T> Ordered<T> {
    fn new() -> Self {
        Self { items: Vec::new(), pos: HashMap::new() }
    }

    fn set(&mut self, k: String, v: T) {
        if let Some(&i) = self.pos.get(&k) {
            self.items[i].1 = v;
        } else {
            self.pos.insert(k.clone(), self.items.len());
            self.items.push((k, v));
        }
    }

    fn get(&self, k: &str) -> Option<&T> {
        self.pos.get(k).map(|&i| &self.items[i].1)
    }

    fn remove(&mut self, k: &str) {
        if let Some(i) = self.pos.remove(k) {
            self.items.remove(i);
            for (j, (key, _)) in self.items.iter().enumerate().skip(i) {
                if let Some(p) = self.pos.get_mut(key) {
                    *p = j;
                }
            }
        }
    }
}

type Cfg = Ordered<Value>;

/// A preset's file, and whether it lies under a `user` folder of the datadir.
type Index = Ordered<(PathBuf, bool)>;

/// `repr(str)`.
fn repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// An OS error the way Python's OSError prints it, as FundaCAD 1's host reported it.
fn io_text(e: &std::io::Error, path: &Path) -> String {
    let p = repr_str(&path.to_string_lossy());
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("[Errno 2] No such file or directory: {p}"),
        std::io::ErrorKind::PermissionDenied => format!("[Errno 13] Permission denied: {p}"),
        _ => format!("{e}: {p}"),
    }
}

/// `open(path)` then `json.load`, an OSError or a ValueError as its text.
fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| io_text(&e, path))?;
    let text = String::from_utf8(bytes).map_err(|e| format!("'utf-8' codec can't decode: {e}"))?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn sorted_names(dir: &Path) -> Option<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Some(names)
}

/// `index_presets`: system presets first, one level of vendor subfolders, then user/default so a user preset shadows
/// a same named system one, keeping the system one's place.
fn index_presets(datadir: &Path, kind: &str) -> Index {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let sysroot = datadir.join("system");
    for v in sorted_names(&sysroot).unwrap_or_default() {
        let kd = sysroot.join(&v).join(kind);
        if kd.is_dir() {
            dirs.push(kd.clone());
            for sub in sorted_names(&kd).unwrap_or_default() {
                let sd = kd.join(&sub);
                if sd.is_dir() {
                    dirs.push(sd);
                }
            }
        }
    }
    dirs.push(datadir.join("user").join("default").join(kind));

    let mut idx = Index::new();
    for d in dirs {
        let Some(entries) = sorted_names(&d) else {
            continue;
        };
        let user = d.strip_prefix(datadir).is_ok_and(|r| r.components().any(|c| c.as_os_str() == "user"));
        for fname in entries {
            if !fname.ends_with(".json") {
                continue;
            }
            let path = d.join(&fname);
            let Ok(v) = read_json(&path) else {
                continue;
            };
            if let Some(Value::String(name)) = v.as_object().and_then(|o| o.get("name")) {
                idx.set(name.clone(), (path, user));
            }
        }
    }
    idx
}

/// `resolve_chain`: one preset flattened along its `inherits` chain, root first and the child overriding its parent,
/// with the names in the chain.
fn resolve_chain(idx: &Index, name: &str) -> Result<(Cfg, Vec<String>), String> {
    let mut chain: Vec<Value> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut cur = Some(name.to_string());
    while let Some(c) = cur.take() {
        if names.contains(&c) {
            break;
        }
        names.push(c.clone());
        let Some((path, _)) = idx.get(&c) else {
            return Err(format!("preset not found: {c}"));
        };
        let v = read_json(path)?;
        cur = match v.as_object().and_then(|o| o.get("inherits")) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        chain.push(v);
    }
    let mut out = Cfg::new();
    for v in chain.into_iter().rev() {
        if let Value::Object(o) = v {
            for (k, x) in o {
                out.set(k, x);
            }
        }
    }
    for k in META_KEYS {
        out.remove(k);
    }
    Ok((out, names))
}

fn is_compatible(idx: &Index, name: &str, chain: &[String]) -> bool {
    let Ok((cfg, _)) = resolve_chain(idx, name) else {
        return false;
    };
    match cfg.get("compatible_printers") {
        Some(Value::Array(a)) => a.iter().any(|s| s.as_str().is_some_and(|s| chain.iter().any(|c| c == s))),
        _ => false,
    }
}

/// `pick_preset`: compatible with the machine, the person's own presets first, then one whose name carries every
/// hint, then alphabetical.
fn pick_preset(idx: &Index, chain: &[String], hints: &[&str]) -> Option<String> {
    let mut user = Vec::new();
    let mut system = Vec::new();
    for (name, (_, is_user)) in &idx.items {
        if is_compatible(idx, name, chain) {
            if *is_user {
                user.push(name.clone());
            } else {
                system.push(name.clone());
            }
        }
    }
    user.sort();
    system.sort();
    for pool in [&user, &system] {
        if let Some(n) = pool.iter().find(|n| hints.iter().all(|h| n.contains(h))) {
            return Some(n.clone());
        }
        if let Some(first) = pool.first() {
            return Some(first.clone());
        }
    }
    None
}

/// `project_settings`: the active machine preset with a compatible process and filament, all flattened, in the key
/// order FundaCAD 1's dict had. A `filament_count` of 0 counts as 1.
pub fn project_settings(datadir: &Path, filament_count: usize) -> Result<Vec<(String, Value)>, String> {
    if !datadir.is_dir() {
        return Err(format!("Orca datadir not found: {}", datadir.display()));
    }
    let conf = read_json(&datadir.join("OrcaSlicer.conf"))?;
    let machine = conf
        .as_object()
        .and_then(|o| o.get("presets"))
        .and_then(|p| p.get("machine"))
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .ok_or("no active machine preset in OrcaSlicer.conf")?
        .to_string();

    let m_idx = index_presets(datadir, "machine");
    let (mut cfg, chain) = resolve_chain(&m_idx, &machine)?;

    let p_idx = index_presets(datadir, "process");
    if let Some(proc_) = pick_preset(&p_idx, &chain, &["0.20"]) {
        if let Ok((pcfg, _)) = resolve_chain(&p_idx, &proc_) {
            for (k, v) in pcfg.items {
                cfg.set(k, v);
            }
            cfg.set("print_settings_id".into(), Value::String(proc_));
        }
    }

    let n = filament_count.max(1);
    let f_idx = index_presets(datadir, "filament");
    if let Some(fil) = pick_preset(&f_idx, &chain, &["PLA"]) {
        if let Ok((fcfg, _)) = resolve_chain(&f_idx, &fil) {
            for (k, v) in fcfg.items {
                let one = match v {
                    Value::Array(mut a) if !a.is_empty() => a.swap_remove(0),
                    other => other,
                };
                cfg.set(k, Value::Array(vec![one; n]));
            }
            cfg.set("filament_settings_id".into(), Value::Array(vec![Value::String(fil); n]));
        }
    }

    if cfg.get("printer_settings_id").is_none() {
        cfg.set("printer_settings_id".into(), Value::String(machine));
    }
    cfg.remove("filament_colour");
    cfg.remove("compatible_printers");
    Ok(cfg.items)
}
