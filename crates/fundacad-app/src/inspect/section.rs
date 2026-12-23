//! Section View, FundaCAD 1's sectionMath.ts: a plane that keeps one side of the model.

use glam::Vec3;
use serde_json::{json, Map, Value};

#[cfg(test)]
#[path = "section_view_tests.rs"]
mod tests;

/// How strongly each ghost level shows the half cut away, sectionMath.ts GHOST_LEVELS.
const GHOST_ALPHA: [f32; 4] = [0.0, 0.06, 0.14, 0.3];
const GHOST_NAMES: [&str; 4] = ["hidden", "faint", "soft", "strong"];
const GHOST_KEYS: [&str; 4] =
    ["tool.section.ghostHidden", "tool.section.ghostFaint", "tool.section.ghostSoft", "tool.section.ghostStrong"];
const GHOST_DEFAULT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// The point the plane was armed at, where the handle stands before any slide.
    pub at: Vec3,
    pub normal: Vec3,
    /// How far the plane slid from `at` along `normal`, mm.
    pub slide: f64,
    /// Keeps the half along `normal`, FundaCAD 1's side +1 and its default.
    pub flip: bool,
    /// An index into `GHOST_ALPHA`.
    pub ghost: u8,
}

impl Section {
    /// A cut across `axis` (0 X, 1 Y, 2 Z) through `centre`.
    pub fn along(axis: usize, centre: Vec3) -> Self {
        Self { at: centre, normal: Vec3::AXES[axis.min(2)], slide: 0.0, flip: true, ghost: GHOST_DEFAULT }
    }

    /// A cut along the plane through `point`, armed at its point nearest `centre`, since a plane's own origin can lie
    /// far off the model.
    pub fn on_plane(point: Vec3, normal: Vec3, centre: Vec3) -> Option<Self> {
        let normal = normal.try_normalize()?;
        let at = centre - normal * (centre - point).dot(normal);
        Some(Self { at, normal, ..Self::along(2, centre) })
    }

    /// Where the plane is along `normal`.
    pub fn offset(&self) -> f32 {
        self.at.dot(self.normal) + self.slide as f32
    }

    pub fn centre(&self) -> Vec3 {
        self.at + self.normal * self.slide as f32
    }

    /// Toward the kept half.
    pub fn kept(&self) -> Vec3 {
        if self.flip {
            self.normal
        } else {
            -self.normal
        }
    }

    pub fn flipped(self) -> Self {
        Self { flip: !self.flip, ..self }
    }

    /// The next ghost level, hidden after the strongest.
    pub fn next_ghost(self) -> Self {
        Self { ghost: (self.ghost + 1) % GHOST_ALPHA.len() as u8, ..self }
    }

    pub fn ghost_alpha(&self) -> f32 {
        GHOST_ALPHA[usize::from(self.ghost).min(3)]
    }

    pub fn ghost_label(&self) -> String {
        crate::i18n::t(GHOST_KEYS[usize::from(self.ghost).min(3)])
    }

    /// The plane as the shader takes it: the points p with n.p <= w are kept.
    pub fn plane(&self) -> [f32; 4] {
        let s = if self.flip { -1.0 } else { 1.0 };
        let n = self.normal * s;
        [n.x, n.y, n.z, self.offset() * s]
    }

    pub fn keeps(&self, p: Vec3) -> bool {
        let [x, y, z, w] = self.plane();
        Vec3::new(x, y, z).dot(p) <= w + 1e-4
    }
}

/// The key FundaCAD 1 saved its cut under: a plane through `origin` slid `offset` along the unit `normal`, keeping the
/// `side` (+1 or -1) of the normal.
pub const KEY: &str = "sectionView";

/// The cut a document was saved with. A bad one reads as none.
pub fn read(doc: &Map<String, Value>) -> Option<Section> {
    let raw = doc.get(KEY)?.as_object()?;
    let vec = |k: &str| -> Option<Vec3> {
        let a = raw.get(k)?.as_array()?;
        let c: Vec<f32> =
            a.iter().map(|c| c.as_f64().filter(|c| c.is_finite()).map(|c| c as f32)).collect::<Option<_>>()?;
        (c.len() == 3).then(|| Vec3::new(c[0], c[1], c[2]))
    };
    let raw_normal = vec("normal")?;
    let unit = raw_normal.try_normalize()?;
    // Left as is when already unit length, so a cut written and read again compares the same.
    let normal = if (raw_normal.length_squared() - 1.0).abs() < 1e-6 { raw_normal } else { unit };
    let slide = raw.get("offset").and_then(Value::as_f64).filter(|o| o.is_finite()).unwrap_or(0.0);
    let flip = raw.get("side").and_then(Value::as_i64) != Some(-1);
    let named = raw.get("ghost").and_then(Value::as_str).and_then(|g| GHOST_NAMES.iter().position(|n| *n == g));
    let ghost = named.map_or(GHOST_DEFAULT, |i| i as u8);
    Some(Section { at: vec("origin")?, normal, slide, flip, ghost })
}

/// Saves `section` on `doc`, keeping the fields of a saved cut this build does not read, or drops it when None.
pub fn write(doc: &mut Map<String, Value>, section: Option<&Section>) {
    let Some(s) = section else {
        doc.remove(KEY);
        return;
    };
    let mut raw = doc.get(KEY).and_then(Value::as_object).cloned().unwrap_or_default();
    raw.insert("origin".into(), json!([s.at.x, s.at.y, s.at.z]));
    raw.insert("normal".into(), json!([s.normal.x, s.normal.y, s.normal.z]));
    raw.insert("offset".into(), json!(s.slide));
    raw.insert("side".into(), json!(if s.flip { 1 } else { -1 }));
    raw.insert("ghost".into(), json!(GHOST_NAMES[usize::from(s.ghost).min(3)]));
    doc.insert(KEY.into(), Value::Object(raw));
}

/// `doc` with `cut` written in, borrowed while it already holds that cut, so Files sees a changed cut as unsaved.
pub fn for_save<'a>(doc: &'a Map<String, Value>, cut: Option<&Section>) -> std::borrow::Cow<'a, Map<String, Value>> {
    if read(doc).as_ref() == cut {
        return std::borrow::Cow::Borrowed(doc);
    }
    let mut doc = doc.clone();
    write(&mut doc, cut);
    std::borrow::Cow::Owned(doc)
}
