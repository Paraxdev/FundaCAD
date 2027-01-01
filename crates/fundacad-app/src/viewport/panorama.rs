//! Imported panoramas, FundaCAD 1's environmentImport.ts: an .hdr or .exr equirect kept at most MAX_WIDTH wide as
//! a Radiance file in the blob store, which a save embeds. The document names it under `environment` with FundaCAD 1's
//! docEnvironment.ts fields, and a FundaCAD 1 document's inline panorama is read too.

#[cfg(test)]
#[path = "panorama_tests.rs"]
mod tests;

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use fundacad_client::Doc;
use glam::Vec3;
use serde_json::{json, Map, Value};
use std::f32::consts::PI;

use super::trace::rooms::{self, Room};

pub const KEY: &str = "environment";
/// The widest one kept, on a graphics card whose textures go that far.
pub const MAX_WIDTH: u32 = 8192;
/// The copy the realtime light bakes from, studio_env.rs SIZE.
pub const LIGHT_WIDTH: u32 = 512;
pub const MAX_BYTES: u64 = 1 << 30;
/// A FundaCAD 1 document's inline panorama is 2k wide, about 12 MiB as a flat Radiance file.
pub const MAX_INLINE: u64 = 64 << 20;
pub const EXTENSIONS: [&str; 2] = ["hdr", "exr"];
pub const MIN_EXPOSURE: f32 = -4.0;
pub const MAX_EXPOSURE: f32 = 4.0;
const PREFIX: &str = "hdr:";
const KEEP: usize = 3;
/// The most texels all of those hold together, two of the widest.
const KEEP_TEXELS: usize = (MAX_WIDTH as usize).pow(2);

#[derive(Clone, Debug, PartialEq)]
pub struct Pano {
    pub width: u32,
    pub height: u32,
    /// Linear light, rows from the top, the top row looking straight up.
    pub rgb: Vec<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Type,
    TooLarge,
    /// More pixels than can be unpacked whole in memory, its width and height.
    TooBig(u32, u32),
    Unreadable,
    NotSaved,
}

impl Refusal {
    pub fn message(self, name: &str) -> String {
        use crate::i18n::tr;
        match self {
            Refusal::Type => tr!("render.hdr.notPanoramaFile", path = name),
            Refusal::TooLarge => tr!("render.hdr.fileTooLarge", path = name, mb = MAX_BYTES / (1024 * 1024)),
            Refusal::TooBig(width, height) => tr!("render.hdr.exrTooBig", name = name, width = width, height = height),
            Refusal::Unreadable => tr!("render.hdr.unreadable", name = name),
            Refusal::NotSaved => tr!("refImage.error.notSaved"),
        }
    }
}

/// How the light is turned and scaled, what the realtime bake and the tracer are keyed by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanoLook {
    pub id: u64,
    /// Degrees about the up axis.
    pub turn: f32,
    /// Stops.
    pub exposure: f32,
}

impl PanoLook {
    /// What a map of it is kept by, its turn is applied where the map is read.
    pub fn unturned(self) -> Self {
        PanoLook { turn: 0.0, ..self }
    }

    pub fn gain(self) -> f32 {
        self.exposure.exp2()
    }
}

/// A blob store hash, or FundaCAD 1's sha256 of its inline panorama, safe to name a file by.
pub fn is_hash(s: &str) -> bool {
    matches!(s.len(), 32 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A file's name without its extension, what a tile shows.
pub fn shown_name(file: &str) -> String {
    let p = Path::new(file);
    p.file_stem().map_or_else(|| file.to_string(), |s| s.to_string_lossy().to_string())
}

pub fn decode(bytes: &[u8]) -> Result<Pano, Refusal> {
    use image::ImageFormat;
    let format = match image::guess_format(bytes) {
        Ok(f @ (ImageFormat::Hdr | ImageFormat::OpenExr)) => f,
        _ => return Err(Refusal::Type),
    };
    let reader = || image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let (width, height) = reader().into_dimensions().map_err(|_| Refusal::Unreadable)?;
    if width < 2 || height < 1 || width < height {
        return Err(Refusal::Unreadable);
    }
    let img = reader().decode().map_err(|e| match e {
        image::ImageError::Limits(_) => Refusal::TooBig(width, height),
        _ => Refusal::Unreadable,
    })?;
    let mut raw = img.into_rgb32f().into_raw();
    for v in raw.iter_mut() {
        *v = if v.is_finite() { v.max(0.0) } else { 0.0 };
    }
    raw.shrink_to_fit();
    // Note: reinterpreted in place where the allocation allows, so a big file is never held twice.
    let rgb = bytemuck::allocation::try_cast_vec(raw)
        .unwrap_or_else(|(_, raw)| raw.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect());
    Ok(Pano { width, height, rgb })
}

/// Each output texel the mean of the source span it covers, as fractions at the edges.
fn spans(src: u32, dst: u32) -> Vec<Vec<(usize, f32)>> {
    let k = src as f64 / dst as f64;
    (0..dst)
        .map(|i| {
            let (a, b) = (i as f64 * k, (i + 1) as f64 * k);
            let mut out = Vec::new();
            let mut j = a.floor() as u32;
            while (j as f64) < b && j < src {
                let w = (b.min(j as f64 + 1.0) - a.max(j as f64)) / (b - a);
                if w > 0.0 {
                    out.push((j as usize, w as f32));
                }
                j += 1;
            }
            out
        })
        .collect()
}

/// Resampled to `width` by half as tall, the equirect's own shape, by area.
pub fn fit(p: &Pano, width: u32) -> Pano {
    let width = width.max(2);
    let height = (width / 2).max(1);
    if p.width == width && p.height == height {
        return p.clone();
    }
    let (cols, rows) = (spans(p.width, width), spans(p.height, height));
    let mut across = vec![[0.0f32; 3]; (width * p.height) as usize];
    for y in 0..p.height as usize {
        for (x, span) in cols.iter().enumerate() {
            let mut c = [0.0; 3];
            for &(j, w) in span {
                let s = p.rgb[y * p.width as usize + j];
                (0..3).for_each(|i| c[i] += s[i] * w);
            }
            across[y * width as usize + x] = c;
        }
    }
    let mut rgb = vec![[0.0f32; 3]; (width * height) as usize];
    for (y, span) in rows.iter().enumerate() {
        for x in 0..width as usize {
            let mut c = [0.0; 3];
            for &(j, w) in span {
                let s = across[j * width as usize + x];
                (0..3).for_each(|i| c[i] += s[i] * w);
            }
            rgb[y * width as usize + x] = c;
        }
    }
    Pano { width, height, rgb }
}

static CARD_SIDE: AtomicU32 = AtomicU32::new(MAX_WIDTH);

/// The widest texture the graphics card takes, told once the viewport has one.
pub fn set_card_side(side: u32) {
    CARD_SIDE.store(side.clamp(2, MAX_WIDTH), Relaxed);
}

/// A Radiance file of the panorama, what the blob store keeps.
pub fn encode(p: &Pano) -> Result<Vec<u8>, Refusal> {
    let px: Vec<image::Rgb<f32>> = p.rgb.iter().map(|c| image::Rgb(*c)).collect();
    let mut out = Vec::new();
    image::codecs::hdr::HdrEncoder::new(&mut out)
        .encode(&px, p.width as usize, p.height as usize)
        .map_err(|_| Refusal::NotSaved)?;
    Ok(out)
}

/// The image's coordinates for a world direction, Z up, seen from inside so the picture is not mirrored, turned
/// `turn` degrees about Z.
pub fn uv(d: Vec3, turn: f32) -> (f32, f32) {
    let u = (-d.y).atan2(d.x) / (2.0 * PI) + 0.5 - turn / 360.0;
    (u - u.floor(), d.z.clamp(-1.0, 1.0).acos() / PI)
}

/// Bilinear, repeating across and clamped at the poles.
pub fn sample(p: &Pano, (u, v): (f32, f32)) -> [f32; 3] {
    let (w, h) = (p.width as i64, p.height as i64);
    let x = u * w as f32 - 0.5;
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |cx: i64, cy: i64| p.rgb[(cy.clamp(0, h - 1) * w + cx.rem_euclid(w)) as usize];
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (a, b, c, e) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    [0, 1, 2].map(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        top + (c[i] + (e[i] - c[i]) * fx - top) * fy
    })
}

pub fn radiance(p: &Pano, look: PanoLook, d: Vec3) -> [f32; 3] {
    let g = look.gain();
    sample(p, uv(d, look.turn)).map(|c| c * g)
}

/// A panorama decoded and ready to light with.
pub struct Held {
    pub full: Pano,
    pub light: Pano,
    /// The tile's colours, sRGB hex, the upper and the lower half's mean.
    pub tint: (u32, u32),
    /// The luminance it sends from all directions on average, at no exposure.
    mean: f32,
}

/// The mean luminance of a decoded panorama as `look` exposes it.
pub fn mean_light(look: PanoLook) -> Option<f32> {
    held(look.id).map(|h| h.mean * look.gain())
}

fn mean_of(p: &Pano) -> f32 {
    let (mut sum, mut area) = (0.0f64, 0.0f64);
    for (y, row) in p.rgb.chunks_exact(p.width.max(1) as usize).enumerate() {
        let w = ((y as f64 + 0.5) / p.height as f64 * std::f64::consts::PI).sin();
        sum += w * row.iter().map(|c| f64::from(luma(*c))).sum::<f64>();
        area += w * row.len() as f64;
    }
    (sum / area.max(1e-9)) as f32
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

static HELD: Mutex<Vec<(u64, Arc<Held>)>> = Mutex::new(Vec::new());

/// A document's panorama hash as the bake and the tracer key it.
pub fn id_of(hash: &str) -> u64 {
    let h = hash.get(..16).and_then(|s| u64::from_str_radix(s, 16).ok());
    h.unwrap_or_else(|| {
        hash.bytes().fold(0xcbf2_9ce4_8422_2325u64, |a, b| (a ^ b as u64).wrapping_mul(0x100_0000_01b3))
    })
}

pub const THUMB_WIDTH: u32 = 256;

/// The picture small and evened out for a tile, BGRA as GPUI's images take it.
pub fn thumbnail(p: &Pano) -> image::RgbaImage {
    let small = fit(p, THUMB_WIDTH);
    let logs: f32 = small.rgb.iter().map(|c| (luma(*c) + 1e-4).ln()).sum();
    toned(&small, 0.3 / (logs / small.rgb.len().max(1) as f32).exp())
}

/// A built in room as a tile shows it, all rooms under one exposure so a dark one looks dark beside a bright one.
pub fn room_thumbnail(room: Room) -> image::RgbaImage {
    toned(&drawn_room(room, THUMB_WIDTH), 1.0)
}

fn toned(small: &Pano, k: f32) -> image::RgbaImage {
    let byte = |v: f32| {
        let v = v * k;
        ((v / (1.0 + v)).powf(1.0 / 2.2) * 255.0).round() as u8
    };
    image::RgbaImage::from_fn(small.width, small.height, |x, y| {
        let [r, g, b] = small.rgb[(y * small.width + x) as usize];
        image::Rgba([byte(b), byte(g), byte(r), 255])
    })
}

fn srgb_hex(c: [f32; 3]) -> u32 {
    let peak = c.iter().copied().fold(1.0f32, f32::max);
    c.map(|v| {
        let v = (v / peak).clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as u32
    })
    .into_iter()
    .fold(0, |a, b| a << 8 | b)
}

/// The mean colour of the upper and the lower half, for a tile.
pub fn tint(p: &Pano) -> (u32, u32) {
    let half = (p.height as usize / 2).max(1) * p.width as usize;
    let mean = |px: &[[f32; 3]]| {
        let n = px.len().max(1) as f32;
        px.iter().fold([0.0; 3], |a, c| [a[0] + c[0] / n, a[1] + c[1] / n, a[2] + c[2] / n])
    };
    let (top, bottom) = p.rgb.split_at(half.min(p.rgb.len()));
    (srgb_hex(mean(top)), srgb_hex(mean(if bottom.is_empty() { top } else { bottom })))
}

pub fn hold(id: u64, full: Pano) -> Arc<Held> {
    let light = fit(&full, LIGHT_WIDTH);
    let h = Arc::new(Held { tint: tint(&light), mean: mean_of(&light), full, light });
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    held.retain(|(i, _)| *i != id);
    held.push((id, h.clone()));
    while held.len() > KEEP || held.len() > 1 && held.iter().map(|(_, h)| h.full.rgb.len()).sum::<usize>() > KEEP_TEXELS
    {
        held.remove(0);
    }
    h
}

pub fn held(id: u64) -> Option<Arc<Held>> {
    let of = |all: &[(u64, Arc<Held>)]| all.iter().find(|(i, _)| *i == id).map(|(_, h)| h.clone());
    let own = of(&HELD.lock().unwrap_or_else(|e| e.into_inner()));
    own.or_else(|| of(&ASIDE.lock().unwrap_or_else(|e| e.into_inner())))
}

/// The panoramas small pictures are drawn in, beside the documents' own so they put none of them out.
static ASIDE: Mutex<Vec<(u64, Arc<Held>)>> = Mutex::new(Vec::new());

/// Holds a small copy of the panorama `hash` names for a tile until [`drop_aside`]: of the one a document holds, else
/// of the Radiance file at `file`. It gets an id of its own, as the documents' are drawn at their full size.
pub fn hold_aside(hash: &str, file: Option<&Path>) -> Option<u64> {
    let (from, id) = (id_of(hash), id_of(hash) ^ 0x5449_4c45);
    if held(id).is_none() {
        let light = match held(from) {
            Some(h) => h.light.clone(),
            None => fit(&decode(&std::fs::read(file?).ok()?).ok()?, LIGHT_WIDTH),
        };
        put_aside(id, light);
    }
    Some(id)
}

/// Holds `light`, LIGHT_WIDTH wide, until [`drop_aside`].
pub fn put_aside(id: u64, light: Pano) {
    let h = Held { tint: tint(&light), mean: mean_of(&light), full: fit(&light, ASIDE_BEHIND), light };
    ASIDE.lock().unwrap_or_else(|e| e.into_inner()).push((id, Arc::new(h)));
}

/// Few enough texels that it stands behind the tile's balls out of focus.
const ASIDE_BEHIND: u32 = 64;

pub fn drop_aside(id: u64) {
    ASIDE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(i, _)| *i != id);
}

/// What the document says lights it.
#[derive(Clone, Debug, PartialEq)]
pub struct DocEnv {
    /// The blob store hash of the Radiance file, or FundaCAD 1's sha256 of its inline one.
    pub hash: String,
    pub name: String,
    pub turn: f32,
    pub exposure: f32,
    /// The saved environment's name, when it came from the library.
    pub saved: Option<String>,
    /// Whether it shows behind the model, FundaCAD 1's envBackground. None follows the setting, and [`write`] leaves
    /// what the document has.
    pub behind: Option<bool>,
}

impl DocEnv {
    pub fn look(&self) -> PanoLook {
        PanoLook { id: id_of(&self.hash), turn: self.turn, exposure: self.exposure }
    }
}

/// A turn brought into 0 to 360, the far end kept so a slider left there does not jump to the near one.
pub fn turn_of(deg: f32) -> f32 {
    if (0.0..=360.0).contains(&deg) {
        deg
    } else {
        deg.rem_euclid(360.0)
    }
}

fn finite(v: Option<&Value>) -> Option<f32> {
    v.and_then(Value::as_f64).filter(|f| f.is_finite()).map(|f| f as f32)
}

pub fn read(doc: &Doc) -> Option<DocEnv> {
    let e = doc.get(KEY)?.as_object()?;
    let s = e.get("settings")?.as_object()?;
    let hash = s.get("environment")?.as_str()?.strip_prefix(PREFIX)?;
    if !is_hash(hash) {
        return None;
    }
    let hdr = e.get("hdr").and_then(Value::as_object);
    let name = hdr.and_then(|h| h.get("name")).and_then(Value::as_str).unwrap_or("environment.hdr");
    Some(DocEnv {
        hash: hash.to_ascii_lowercase(),
        name: name.to_string(),
        turn: turn_of(finite(s.get("envRotation")).unwrap_or(0.0)),
        exposure: finite(s.get("envExposure")).unwrap_or(0.0).clamp(MIN_EXPOSURE, MAX_EXPOSURE),
        saved: e.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).map(str::to_string),
        behind: s.get("envBackground").and_then(Value::as_bool),
    })
}

/// Sets the document's panorama, the fields this build does not know kept; None puts a built in room back.
pub fn write(doc: &mut Doc, env: Option<&DocEnv>, size: Option<(u32, u32)>) {
    let Some(env) = env else {
        doc.remove(KEY);
        return;
    };
    let entry = doc.entry(KEY).or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    let e = entry.as_object_mut().expect("an object");
    let same = e
        .get("settings")
        .and_then(|s| s.get("environment"))
        .and_then(Value::as_str)
        .is_some_and(|h| h.strip_prefix(PREFIX) == Some(env.hash.as_str()));
    let settings = e.entry("settings").or_insert_with(|| json!({}));
    if !settings.is_object() {
        *settings = json!({});
    }
    let s = settings.as_object_mut().expect("an object");
    s.insert("environment".into(), json!(format!("{PREFIX}{}", env.hash)));
    s.insert("envRotation".into(), json!(env.turn));
    s.insert("envExposure".into(), json!(env.exposure));
    if let Some(behind) = env.behind {
        s.insert("envBackground".into(), json!(behind));
    }
    match &env.saved {
        Some(n) => e.insert("name".into(), json!(n)),
        None => e.remove("name"),
    };
    if !same {
        let mut hdr = Map::new();
        hdr.insert("name".into(), json!(env.name));
        if let Some((w, h)) = size {
            hdr.insert("width".into(), json!(w));
            hdr.insert("height".into(), json!(h));
        }
        hdr.insert("image".into(), json!(env.hash));
        e.insert("hdr".into(), Value::Object(hdr));
    }
}

/// The panorama's Radiance bytes: the blob the document names, or FundaCAD 1's inline deflated copy.
pub fn bytes_of(doc: &Doc, blob_dir: Option<&Path>, hash: &str) -> Option<Vec<u8>> {
    let hdr = doc.get(KEY)?.get("hdr")?;
    if let (Some(dir), Some(image)) = (blob_dir, hdr.get("image").and_then(Value::as_str)) {
        let b = Some(image).filter(|h| crate::refimage::is_hash(h)).map(|h| crate::refimage::blob_path(dir, h));
        if let Some(Ok(b)) = b.map(std::fs::read) {
            return Some(b);
        }
    }
    let inline = hdr.get("data").and_then(Value::as_str)?;
    if hdr.get("encoding").and_then(Value::as_str) != Some("rgbe-deflate-base64")
        || hdr.get("sha256").and_then(Value::as_str) != Some(hash)
    {
        return None;
    }
    inflate_base64(inline)
}

pub fn inflate_base64(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let packed = base64::engine::general_purpose::STANDARD.decode(text.trim()).ok()?;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(packed.as_slice()).take(MAX_INLINE + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= MAX_INLINE).then_some(out)
}

/// What an import keeps: the panorama at its stored size, its Radiance bytes and their blob hash.
pub struct Imported {
    pub pano: Pano,
    pub hash: String,
    /// The file's own size when it was kept smaller.
    pub shrunk_from: Option<(u32, u32)>,
}

/// Reads, decodes, shrinks and stores a picked file, off the UI thread.
pub fn import(path: &Path, blob_dir: &Path) -> Result<Imported, Refusal> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    if !ext.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
        return Err(Refusal::Type);
    }
    let len = std::fs::metadata(path).map_err(|_| Refusal::Unreadable)?.len();
    if len > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let bytes = std::fs::read(path).map_err(|_| Refusal::Unreadable)?;
    import_bytes(&bytes, blob_dir, CARD_SIDE.load(Relaxed))
}

/// Kept no wider than `most`, and 2:1.
pub fn import_bytes(bytes: &[u8], blob_dir: &Path, most: u32) -> Result<Imported, Refusal> {
    let source = decode(bytes)?;
    let width = source.width.min(most);
    let shrunk_from = (width < source.width).then_some((source.width, source.height));
    let pano = if (source.width, source.height * 2) == (width, width) { source } else { fit(&source, width) };
    let rgbe = encode(&pano)?;
    let hash = crate::refimage::store_blob(blob_dir, &rgbe).map_err(|_| Refusal::NotSaved)?;
    Ok(Imported { pano, hash, shrunk_from })
}

pub const ROOM_WIDTH: u32 = 2048;
/// The panels have hard edges, which stair step behind the model unless a texel averages this many looks a side.
const ROOM_TAPS: u32 = 3;

/// The room as a panorama laid out as an imported one, for showing it. The last one made is kept for the other view.
pub fn of_room(room: Room) -> Arc<Pano> {
    static LAST: Mutex<Option<(Room, Arc<Pano>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = last.as_ref().filter(|(r, _)| *r == room) {
        return p.clone();
    }
    let p = Arc::new(drawn_room(room, ROOM_WIDTH));
    *last = Some((room, p.clone()));
    p
}

fn drawn_room(room: Room, width: u32) -> Pano {
    let height = width / 2;
    let fine = |i: u32, tap: u32, n: u32| (i as f32 + (tap as f32 + 0.5) / ROOM_TAPS as f32) / n as f32;
    let texel = |col: u32, row: u32| {
        let mut sum = [0.0; 3];
        for (i, j) in (0..ROOM_TAPS).flat_map(|j| (0..ROOM_TAPS).map(move |i| (i, j))) {
            let (st, ct) = (fine(row, j, height) * PI).sin_cos();
            let (sa, ca) = ((0.5 - fine(col, i, width)) * 2.0 * PI).sin_cos();
            let c = rooms::radiance(room, [st * ca, st * sa, ct]);
            (0..3).for_each(|k| sum[k] += c[k]);
        }
        sum.map(|c| c / (ROOM_TAPS * ROOM_TAPS) as f32)
    };
    let mut rgb = vec![[0.0; 3]; (width * height) as usize];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let rows = (height as usize).div_ceil(threads);
    std::thread::scope(|s| {
        for (part, out) in rgb.chunks_mut(rows * width as usize).enumerate() {
            s.spawn(move || {
                for (i, c) in out.iter_mut().enumerate() {
                    *c = texel(i as u32 % width, (part * rows) as u32 + i as u32 / width);
                }
            });
        }
    });
    Pano { width, height, rgb }
}
