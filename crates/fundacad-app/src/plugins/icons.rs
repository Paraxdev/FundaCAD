//! The icons a package ships in `icons/`: `<name>.svg` in the ink color and `<name>.accent.svg` over it in the theme
//! accent, drawn like the app's own. docs/fc2/plugin-icons.md has the rules, which this holds a file to so a package
//! can bring shapes and nothing else.

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, LazyLock, RwLock};

use gpui::prelude::FluentBuilder as _;
use gpui::{div, px, Hsla, IntoElement, ParentElement as _, Styled as _};
use sha2::{Digest as _, Sha256};

use super::{manifest, Found};
use crate::theme::Theme;

const MAX_BYTES: u64 = 24 * 1024;
const MAX_FILES: usize = 64;
/// Drawing a curve takes memory that grows with its numbers, so they stay near the 24 grid.
const MAX_NUMBER: f64 = 1000.;
/// Asset folders of packages start with this. The rest hashes what is in them, since GPUI caches an icon by its path.
const FOLDER: &str = "pkg-";
/// What a plugin without an icon of its own shows.
pub const GENERIC: &str = "plugin";

static SHIPPED: LazyLock<RwLock<HashMap<String, Arc<[u8]>>>> = LazyLock::new(Default::default);
static MARKS: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

/// The marks of the plugins published with the app, whose icons the app ships.
const BUNDLED: &[(&str, &str)] = &[
    ("FundaCAD.Drawings", "drawings/drawing"),
    ("FundaCAD.ExtraParameters", "extraParams/sliders"),
    ("FundaCAD.Gamepad", "move"),
    ("FundaCAD.Gears", "gears/gear"),
    ("FundaCAD.Navigation", "views"),
    ("FundaCAD.Onshape", "import"),
    ("FundaCAD.Organic", "organic/nodeBody"),
    ("FundaCAD.PrintToolbox", "toolbox/teardrop"),
    ("FundaCAD.Printing", "printing/print"),
    ("FundaCAD.Screws", "screws/fasteners"),
    ("FundaCAD.SpaceMouse", "move"),
    ("FundaCAD.Texture", "texture/texture"),
];

/// The file behind an asset path like `icons/pkg-<hash>/<name>.svg`.
pub fn bytes(path: &str) -> Option<Arc<[u8]>> {
    path.strip_prefix("icons/").filter(|p| p.starts_with(FOLDER))?;
    SHIPPED.read().unwrap_or_else(|e| e.into_inner()).get(path).cloned()
}

fn name_ok(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The icons one package folder holds, readable by the app from here on.
#[derive(Debug, Default)]
pub struct Own {
    folder: String,
    names: BTreeSet<String>,
}

impl Own {
    pub fn read(package: &Path) -> Self {
        let Ok(rd) = std::fs::read_dir(package.join("icons")) else { return Self::default() };
        let mut paths: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        let mut files = Vec::new();
        let mut seen = 0;
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".svg")) else {
                continue;
            };
            let refuse = |why: &str| log::warn!("{}: icon refused: {why}", path.display());
            seen += 1;
            if seen > MAX_FILES {
                refuse("a package may hold 64 icon files");
                break;
            }
            if !name_ok(name.strip_suffix(".accent").unwrap_or(name)) {
                refuse("the name is not plain");
            } else if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_BYTES) {
                refuse("it is over 24 KB");
            } else {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| Ok((check(&s)?, s))) {
                    Ok((paths, svg)) => files.push((name.to_owned(), svg, paths > 0)),
                    Err(why) => refuse(&why),
                }
            }
        }
        if files.is_empty() {
            return Self::default();
        }
        let mut hash = Sha256::new();
        for (name, svg, _) in &files {
            hash.update(name.as_bytes());
            hash.update([0]);
            hash.update(svg.as_bytes());
            hash.update([0]);
        }
        let folder = hash.finalize().iter().take(8).fold(FOLDER.to_owned(), |s, b| format!("{s}{b:02x}"));
        let draws: BTreeSet<&str> = files.iter().filter(|f| f.2).map(|f| f.0.as_str()).collect();
        let shown = |n: &str| draws.contains(n) || draws.contains(format!("{n}.accent").as_str());
        let names = files.iter().map(|f| &f.0).filter(|n| !n.ends_with(".accent") && shown(n)).cloned().collect();
        let mut shipped = SHIPPED.write().unwrap_or_else(|e| e.into_inner());
        for (name, svg, _) in files {
            shipped.insert(format!("icons/{folder}/{name}.svg"), svg.into_bytes().into());
        }
        Self { folder, names }
    }

    /// The name `ui::icon` draws the package's `name` by.
    pub fn icon(&self, name: &str) -> Option<String> {
        self.names.contains(name).then(|| format!("{}/{name}", self.folder))
    }

    /// A form's icon: the one it names, else one named like its type, else the package's `glyph` or `icon`.
    pub fn glyph(&self, named: Option<&str>, ty: &str) -> Option<String> {
        match named {
            Some(n) => self.icon(n),
            None => [ty, "glyph", "icon"].iter().find_map(|n| self.icon(n)),
        }
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }
}

/// Reads the marks of the plugins found, again after each install.
pub fn mark_all(found: &[Found]) {
    let marks = found.iter().filter_map(|f| {
        let icon = Own::read(f.dir.as_ref()?).icon("icon")?;
        Some((f.manifest.id.to_lowercase(), icon))
    });
    *MARKS.write().unwrap_or_else(|e| e.into_inner()) = marks.collect();
}

/// The icon a plugin goes by in lists.
pub fn mark(id: &str) -> String {
    if let Some(own) = MARKS.read().unwrap_or_else(|e| e.into_inner()).get(&id.to_lowercase()) {
        return own.clone();
    }
    bundled(id).unwrap_or(GENERIC).to_owned()
}

pub fn bundled(id: &str) -> Option<&'static str> {
    BUNDLED.iter().find(|(b, _)| manifest::same_id(b, id)).map(|(_, icon)| *icon)
}

/// A plugin's mark on its tile, before its name in a list.
pub fn tile(t: &Theme, icon: &str, faded: bool) -> impl IntoElement {
    let ink: Hsla = t.text.into();
    div()
        .size(px(40.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(crate::theme::R_MD))
        .squircle()
        .bg(t.raised)
        .when(faded, |d| d.opacity(0.5))
        .child(crate::ui::icon(icon, 28., ink))
}

/// Only `<svg>` and filled `<path>`s in one color on the 24 grid. No links, images, styles or scripts get through.
/// Gives the number of paths. tools/icons/check.py holds authors to the same, samples.json there keeps the two alike.
pub fn check(svg: &str) -> Result<usize, String> {
    let mut depth = 0;
    let mut paths = 0;
    let mut rest = svg.trim_start_matches('\u{feff}').trim();
    let mut closed = false;
    while !rest.is_empty() {
        let body = rest.strip_prefix('<').ok_or("text between the elements")?;
        let (tag, after) = body.split_once('>').ok_or("an element is not closed")?;
        rest = after.trim_start();
        if closed {
            return Err("something after the svg element".into());
        }
        match (depth, tag) {
            (1, "/svg") => (depth, closed) = (0, true),
            (2, "/path") => depth = 1,
            (0, _) => {
                let single = tag.strip_suffix('/');
                let a = attributes(single.unwrap_or(tag).strip_prefix("svg").ok_or("the root is not an svg element")?)?;
                let one = |k: &str| a.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
                if one("xmlns") != Some("http://www.w3.org/2000/svg") {
                    return Err("xmlns is not http://www.w3.org/2000/svg".into());
                }
                if one("viewBox") != Some("0 0 24 24") {
                    return Err("viewBox is not 0 0 24 24".into());
                }
                if one("fill") != Some("currentColor") {
                    return Err("the svg element needs fill=\"currentColor\"".into());
                }
                if let Some((k, _)) =
                    a.iter().find(|(k, _)| !["xmlns", "viewBox", "fill", "width", "height"].contains(k))
                {
                    return Err(format!("{k} on the svg element"));
                }
                // The size decides how far a drawing reaches past the room an icon has.
                if ["width", "height"].iter().any(|k| one(k).is_some_and(|v| v != "24")) {
                    return Err("width and height are 24 or left out".into());
                }
                if single.is_some() {
                    closed = true;
                } else {
                    depth = 1;
                }
            }
            (1, _) => {
                let single = tag.strip_suffix('/');
                let a = attributes(
                    single.unwrap_or(tag).strip_prefix("path").ok_or("only path elements draw in an icon")?,
                )?;
                if !a.iter().any(|(k, _)| *k == "d") {
                    return Err("a path without d".into());
                }
                for (k, v) in a {
                    let ok = match k {
                        "d" => outline(v).map(|()| true)?,
                        "fill-opacity" => v.parse::<f32>().is_ok_and(|o| o > 0. && o <= 1.),
                        "fill-rule" => v == "evenodd" || v == "nonzero",
                        _ => false,
                    };
                    if !ok {
                        return Err(format!("{k} on a path"));
                    }
                }
                paths += 1;
                if single.is_none() {
                    depth = 2;
                }
            }
            _ => return Err("an element inside a path".into()),
        }
    }
    if closed {
        Ok(paths)
    } else {
        Err("the svg element is not closed".into())
    }
}

fn outline(d: &str) -> Result<(), String> {
    let mut rest = blank(d);
    let mut drawn = false;
    if !rest.starts_with(['M', 'm']) {
        return Err("a path starts with M".into());
    }
    while let Some(c) = rest.chars().next() {
        let takes = match c.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'A' => 7,
            'Z' => 0,
            _ => return Err(format!("{c:?} in a path")),
        };
        rest = blank(&rest[1..]);
        let mut sets = 0;
        while takes > 0 {
            for k in 0..takes {
                if sets + k > 0 {
                    rest = blank(rest);
                    rest = blank(rest.strip_prefix(',').unwrap_or(rest));
                }
                let flag = takes == 7 && (k == 3 || k == 4);
                let len = if flag { usize::from(rest.starts_with(['0', '1'])) } else { number(rest) };
                let value = rest[..len].parse::<f64>().map_err(|_| format!("{c} lacks numbers"))?;
                if value.abs() > MAX_NUMBER {
                    return Err(format!("a number over {MAX_NUMBER} in a path"));
                }
                rest = &rest[len..];
            }
            sets += 1;
            if !blank(rest).starts_with(|c: char| c.is_ascii_digit() || "+-.,".contains(c)) {
                break;
            }
        }
        drawn |= sets > usize::from(c.eq_ignore_ascii_case(&'m'));
        rest = blank(rest);
    }
    if drawn {
        Ok(())
    } else {
        Err("a path that draws nothing".into())
    }
}

fn blank(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\r', '\n'])
}

/// The length of the number `s` starts with, 0 without one.
fn number(s: &str) -> usize {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let sign = |s: &str| usize::from(s.starts_with(['+', '-']));
    let start = sign(s);
    let whole = digits(&s[start..]);
    let mut end = start + whole;
    let mut fraction = 0;
    if s[end..].starts_with('.') {
        fraction = digits(&s[end + 1..]);
        end += 1 + fraction;
    }
    if whole + fraction == 0 {
        return 0;
    }
    if let Some(power) = s[end..].strip_prefix(['e', 'E']) {
        let sign = sign(power);
        let digits = digits(&power[sign..]);
        if digits > 0 {
            end += 1 + sign + digits;
        }
    }
    end
}

fn attributes(mut s: &str) -> Result<Vec<(&str, &str)>, String> {
    let mut out: Vec<(&str, &str)> = Vec::new();
    while !s.trim().is_empty() {
        let t = s.trim_start();
        if t.len() == s.len() {
            return Err("attributes run together".into());
        }
        let (name, value) = t.split_once('=').ok_or("an attribute has no value")?;
        let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'').ok_or("a value has no quotes")?;
        let (value, after) = value[1..].split_once(quote).ok_or("a value is not closed")?;
        if value.contains(['&', '<']) || out.iter().any(|(n, _)| *n == name) {
            return Err(format!("{name} is not plain"));
        }
        out.push((name, value));
        s = after;
    }
    Ok(out)
}
