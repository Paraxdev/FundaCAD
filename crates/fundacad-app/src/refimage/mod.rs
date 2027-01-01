//! Reference images, FundaCAD 1's plugins/FundaCAD.ReferenceImages: a PNG or JPEG on a plane to sketch over. The
//! document keeps them under `referenceImages` with FundaCAD 1's fields, each entry whole so a field this build does
//! not know survives, and the picture's bytes in the blob store by hash, which a save embeds like imported geometry.

pub mod decode;
pub mod mips;

#[cfg(test)]
#[path = "reference_image_tests.rs"]
pub(crate) mod tests;

use std::path::Path;

use fundacad_client::Doc;
use glam::{DVec2, Vec3};
use serde_json::{json, Map, Value};

use crate::sketch::Plane;

pub const KEY: &str = "referenceImages";
pub const MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const MIN_OPACITY: f64 = 0.05;
/// Where an inserted image starts, before it is calibrated.
pub const START_WIDTH: f64 = 100.0;
const START_OPACITY: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct RefImage {
    pub id: String,
    pub name: String,
    /// The blob store hash of the file's bytes.
    pub image: String,
    pub mime: String,
    /// Pixel size, which fixes the aspect.
    pub px: [f64; 2],
    /// The picture is turned the way its camera was held, and `px` with it.
    pub upright: bool,
    pub plane: Value,
    /// A datum plane the image follows when the datum moves.
    pub plane_id: Option<String>,
    /// The centre, in the plane's own frame.
    pub at: [f64; 2],
    pub width: f64,
    /// Degrees, counter clockwise about the plane normal.
    pub angle: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    pub opacity: f64,
    pub locked: bool,
    pub hidden: bool,
}

fn num(v: Option<&Value>, d: f64) -> f64 {
    v.and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(d)
}

fn pair(v: Option<&Value>, d: [f64; 2]) -> [f64; 2] {
    match v.and_then(Value::as_array).map(Vec::as_slice) {
        Some([a, b]) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() => [a, b],
            _ => d,
        },
        _ => d,
    }
}

pub fn is_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// None for an entry with no image to draw.
pub fn read(raw: &Value) -> Option<RefImage> {
    let id = raw.get("id")?.as_str()?.to_string();
    let image = raw.get("image")?.as_str().filter(|h| is_hash(h))?.to_string();
    let s = |k: &str| raw.get(k).and_then(Value::as_str);
    let px = pair(raw.get("px"), [1.0, 1.0]);
    let width = num(raw.get("width"), START_WIDTH);
    let plane = raw.get("plane").filter(|p| Plane::from_spec(p).is_some()).cloned().unwrap_or(json!("XY"));
    Some(RefImage {
        name: s("name").filter(|n| !n.trim().is_empty()).unwrap_or(&id).to_string(),
        id,
        image,
        mime: s("mime").unwrap_or("image/png").to_string(),
        px: if px[0] > 0.0 && px[1] > 0.0 { px } else { [1.0, 1.0] },
        upright: raw.get("upright") == Some(&Value::Bool(true)),
        plane,
        plane_id: s("planeId").filter(|p| !p.is_empty()).map(str::to_string),
        at: pair(raw.get("at"), [0.0, 0.0]),
        width: if width > 0.0 { width } else { START_WIDTH },
        angle: num(raw.get("angle"), 0.0),
        flip_x: raw.get("flipX") == Some(&Value::Bool(true)),
        flip_y: raw.get("flipY") == Some(&Value::Bool(true)),
        opacity: num(raw.get("opacity"), START_OPACITY).clamp(MIN_OPACITY, 1.0),
        locked: raw.get("locked") == Some(&Value::Bool(true)),
        hidden: raw.get("hidden") == Some(&Value::Bool(true)),
    })
}

/// What decides the pixels an image shows: the blob, whether it is turned upright, and the size it was entered with.
pub type Picture = (String, bool, [u32; 2]);

pub fn picture(r: &RefImage) -> Picture {
    (r.image.clone(), r.upright, r.px.map(|v| v as u32))
}

/// The first of a repeated id wins, as in FundaCAD 1, since a patch finds that one.
pub fn list(doc: &Doc) -> Vec<RefImage> {
    let mut out: Vec<RefImage> = Vec::new();
    for r in doc.get(KEY).and_then(Value::as_array).into_iter().flatten().filter_map(read) {
        if out.iter().all(|o| o.id != r.id) {
            out.push(r);
        }
    }
    out
}

pub fn height_of(r: &RefImage) -> f64 {
    if r.px[0] > 0.0 {
        r.width * r.px[1] / r.px[0]
    } else {
        r.width
    }
}

fn turn(p: DVec2, deg: f64) -> DVec2 {
    let (s, c) = deg.to_radians().sin_cos();
    DVec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// A point of the image, 0 to 1 from its left edge and its top edge, in the plane's frame.
pub fn image_to_plane(r: &RefImage, uv: DVec2) -> DVec2 {
    let sx = if r.flip_x { -1.0 } else { 1.0 };
    let sy = if r.flip_y { -1.0 } else { 1.0 };
    let local = DVec2::new((uv.x - 0.5) * r.width * sx, (0.5 - uv.y) * height_of(r) * sy);
    turn(local, r.angle) + DVec2::from(r.at)
}

/// The inverse of `image_to_plane`.
pub fn plane_to_image(r: &RefImage, p: DVec2) -> DVec2 {
    let sx = if r.flip_x { -1.0 } else { 1.0 };
    let sy = if r.flip_y { -1.0 } else { 1.0 };
    let local = turn(p - DVec2::from(r.at), -r.angle);
    DVec2::new(local.x / (r.width * sx) + 0.5, 0.5 - local.y / (height_of(r) * sy))
}

pub fn on_image(r: &RefImage, p: DVec2) -> bool {
    let uv = plane_to_image(r, p);
    (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y)
}

/// The centre and width that put `a` and `b` `distance` apart, scaled about `a`. None when the points coincide or the
/// distance is not a length.
pub fn calibrate(r: &RefImage, a: DVec2, b: DVec2, distance: f64) -> Option<([f64; 2], f64)> {
    let d = a.distance(b);
    if !(d > 1e-9) || !distance.is_finite() || !(distance > 0.0) {
        return None;
    }
    let s = distance / d;
    let at = a + (DVec2::from(r.at) - a) * s;
    Some((at.into(), r.width * s))
}

/// Where a drag that took the image at `from` with its centre at `start` puts the centre once the cursor is at `to`.
pub fn dragged(start: [f64; 2], from: DVec2, to: DVec2) -> [f64; 2] {
    (DVec2::from(start) + (to - from)).into()
}

/// Where a cursor ray meets the image's plane, in the plane's frame, None when it runs along or away from it.
pub fn ray_on_plane(plane: &Plane, origin: Vec3, dir: Vec3) -> Option<DVec2> {
    plane.hit(origin, dir)
}

/// The texture corners in the order the quad draws them, top left, top right, bottom right, bottom left.
pub const UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The image's corners in the plane's frame, matching `UVS`.
pub fn corners(r: &RefImage) -> [DVec2; 4] {
    UVS.map(|[u, v]| image_to_plane(r, DVec2::new(u as f64, v as f64)))
}

/// The plane an image sits on now: its datum's as last built when it follows one, else its own.
pub fn plane_of(r: &RefImage, result: &Map<String, Value>) -> Plane {
    r.plane_id
        .as_deref()
        .and_then(|id| result.get("datumPlanes")?.get(id))
        .and_then(Plane::from_spec)
        .or_else(|| Plane::from_spec(&r.plane))
        .unwrap_or_else(|| Plane::named("XY").expect("XY is a named plane"))
}

/// The image's corners in world space.
pub fn world_corners(r: &RefImage, result: &Map<String, Value>) -> [Vec3; 4] {
    let plane = plane_of(r, result);
    corners(r).map(|q| plane.to_3d(q).as_vec3())
}

/// What an inserted image lands on.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    /// XY, XZ or YZ.
    Named(String),
    /// A datum plane, with where it is now.
    Datum { id: String, plane: Value },
    /// A flat face, as the plane it had when picked.
    Face(Value),
}

impl Anchor {
    fn write(&self, e: &mut Map<String, Value>) {
        match self {
            Anchor::Named(n) => {
                e.insert("plane".into(), json!(n));
            }
            Anchor::Datum { id, plane } => {
                e.insert("plane".into(), plane.clone());
                e.insert("planeId".into(), json!(id));
            }
            Anchor::Face(plane) => {
                e.insert("plane".into(), plane.clone());
            }
        }
    }
}

pub fn fresh_id(doc: &Doc) -> String {
    let taken: Vec<&str> =
        doc.get(KEY).and_then(Value::as_array).into_iter().flatten().filter_map(|e| e.get("id")?.as_str()).collect();
    let mut i = taken.len() + 1;
    while taken.contains(&format!("ri{i}").as_str()) {
        i += 1;
    }
    format!("ri{i}")
}

/// A new entry as FundaCAD 1 writes one, and that the picture is upright.
pub fn entry(id: &str, name: &str, hash: &str, mime: &str, px: [u32; 2], anchor: &Anchor) -> Map<String, Value> {
    let mut e = Map::new();
    e.insert("id".into(), json!(id));
    e.insert("name".into(), json!(name));
    e.insert("image".into(), json!(hash));
    e.insert("mime".into(), json!(mime));
    e.insert("px".into(), json!(px));
    e.insert("upright".into(), json!(true));
    anchor.write(&mut e);
    e.insert("at".into(), json!([0.0, 0.0]));
    e.insert("width".into(), json!(START_WIDTH));
    e.insert("angle".into(), json!(0.0));
    e.insert("flipX".into(), json!(false));
    e.insert("flipY".into(), json!(false));
    e.insert("opacity".into(), json!(START_OPACITY));
    e.insert("locked".into(), json!(false));
    e.insert("hidden".into(), json!(false));
    e
}

fn entries(doc: &mut Doc) -> &mut Vec<Value> {
    let slot = doc.entry(KEY).or_insert_with(|| json!([]));
    if !slot.is_array() {
        *slot = json!([]);
    }
    slot.as_array_mut().expect("made an array above")
}

pub fn insert(doc: &mut Doc, entry: Map<String, Value>) {
    entries(doc).push(Value::Object(entry));
}

/// Sets `change`'s fields on the entry `id`, the rest of it kept.
pub fn patch(doc: &mut Doc, id: &str, change: &Map<String, Value>) -> Result<(), String> {
    let e = entries(doc)
        .iter_mut()
        .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("no reference image {id}"))?;
    for (k, v) in change {
        e.insert(k.clone(), v.clone());
    }
    Ok(())
}

/// Removes the entry `id`, and the list with it once empty, so a document that never kept one stays as it was.
pub fn remove(doc: &mut Doc, id: &str) -> Result<(), String> {
    let list = entries(doc);
    let before = list.len();
    list.retain(|e| e.get("id").and_then(Value::as_str) != Some(id));
    if list.len() == before {
        return Err(format!("no reference image {id}"));
    }
    if list.is_empty() {
        doc.remove(KEY);
    }
    Ok(())
}

/// A typed width, None when it is not a length.
pub fn checked_width(w: f64) -> Option<f64> {
    (w.is_finite() && w > 0.0).then_some(w)
}

pub fn clamp_opacity(o: f64) -> f64 {
    if o.is_finite() {
        o.clamp(MIN_OPACITY, 1.0)
    } else {
        START_OPACITY
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a PNG or JPEG by its first bytes.
    Type,
    TooLarge,
    /// The bytes say PNG or JPEG but do not decode.
    Unreadable,
    NotSaved,
}

impl Refusal {
    pub fn message(self, name: &str) -> String {
        use crate::i18n::tr;
        match self {
            Refusal::Type => tr!("refImage.error.type"),
            Refusal::TooLarge => tr!("refImage.error.size", mb = MAX_BYTES / (1024 * 1024)),
            Refusal::Unreadable => tr!("refImage.error.unreadable", name = name),
            Refusal::NotSaved => tr!("refImage.error.notSaved"),
        }
    }
}

/// The MIME type the first bytes show, of a PNG, a JPEG or a WebP.
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    use crate::home::background::{sniff, ImageKind};
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    match sniff(head)? {
        ImageKind::Png => Some("image/png"),
        ImageKind::Jpeg => Some("image/jpeg"),
    }
}

/// The bytes' MIME type, or why they cannot be a reference image.
pub fn check(bytes: &[u8]) -> Result<&'static str, Refusal> {
    // A WebP reference image would not open in the builds before it could be read, material pictures take one.
    let mime = sniff(bytes).filter(|m| *m != "image/webp").ok_or(Refusal::Type)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    Ok(mime)
}

/// The blob's path in the store.
pub fn blob_path(dir: &Path, hash: &str) -> std::path::PathBuf {
    dir.join(format!("{hash}.bbrep"))
}

/// Puts `bytes` in the blob store under their hash, which the document names them by.
pub fn store_blob(dir: &Path, bytes: &[u8]) -> Result<String, Refusal> {
    let hash = fundacad_format::container::hash_bytes(bytes);
    let dest = blob_path(dir, &hash);
    if dest.is_file() {
        return Ok(hash);
    }
    std::fs::create_dir_all(dir).map_err(|_| Refusal::NotSaved)?;
    let tmp = dir.join(format!("{hash}.tmp-{}", std::process::id()));
    let written = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &dest));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(Refusal::NotSaved);
    }
    Ok(hash)
}

/// The anchor a selection gives: its first plane or flat face, else XY. `flat` says whether a picked face is flat.
pub fn anchor_of(
    picks: &[crate::selection::Pick],
    datum_plane: impl Fn(&str) -> Option<Plane>,
    flat: impl Fn(&crate::selection::Pick) -> bool,
) -> Anchor {
    use crate::selection::Pick;
    for p in picks {
        match p {
            Pick::Plane { id } if Plane::named(id).is_some() => return Anchor::Named(id.clone()),
            Pick::Plane { id } => {
                if let Some(plane) = datum_plane(id) {
                    return Anchor::Datum { id: id.clone(), plane: plane.spec() };
                }
            }
            Pick::Face { point, normal, .. } if flat(p) => {
                return Anchor::Face(Plane::on_face(Vec3::from(*point), Vec3::from(*normal)).spec());
            }
            _ => {}
        }
    }
    Anchor::Named("XY".into())
}
