//! The small picture of the model inside a document file, for Home and the file managers. It is a throwaway cache:
//! it names the document it was drawn for by hash, and one that does not match, or is damaged, is no picture.

use std::io::{Read, Seek, SeekFrom};

use base64::Engine;
use blake2::digest::consts::U16;
use blake2::{Blake2b, Digest};

use crate::fnda::{self, Entry, RepairReport, CODEC_DEFLATE, CODEC_RAW, KIND_DOCUMENT, KIND_PREVIEW};
use crate::json_doc::EMBEDDED_GEOMETRY_KEY;

/// Top-level key of a JSON document holding the picture.
pub const PREVIEW_KEY: &str = "preview";

/// The largest JPEG a file holds, a larger one is left out.
pub const MAX_BYTES: usize = 512 * 1024;

/// How far a readable document is searched, past it lies a file whose picture is not worth the wait.
const MAX_TEXT: u64 = 32 << 20;
const MAX_TABLE: u64 = 4 << 20;
const PIECE: usize = 64 << 10;
const HASH_LEN: usize = 16;

type Blake2b128 = Blake2b<U16>;

/// The JPEG inside a document file, None when there is none that belongs to what the file holds.
pub fn read<R: Read + Seek>(file: &mut R) -> Option<Vec<u8>> {
    let mut magic = [0u8; 8];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut magic).ok()?;
    let jpeg = if &magic == fnda::MAGIC { read_binary(file)? } else { read_json(file)? };
    (fits(&jpeg)).then_some(jpeg)
}

/// Whether `jpeg` is a picture a document file may hold.
pub(crate) fn fits(jpeg: &[u8]) -> bool {
    jpeg.len() <= MAX_BYTES && jpeg.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// The bytes of the binary section: the hash of the document section, then the JPEG.
pub(crate) fn section(document: &[u8], jpeg: &[u8]) -> Vec<u8> {
    let mut out = Blake2b128::digest(document).to_vec();
    out.extend_from_slice(jpeg);
    out
}

/// The value of the readable document's key, `body` being all the text before it.
pub(crate) fn value(body: &str, jpeg: &[u8]) -> String {
    let of = sum(Blake2b128::new_with_prefix(body), jpeg);
    format!("{{ \"of\": \"{of}\", \"jpeg\": \"{}\" }}", base64::engine::general_purpose::STANDARD.encode(jpeg))
}

/// The hash in the readable document, of the text before the picture and then of the picture itself.
fn sum(text: Blake2b128, jpeg: &[u8]) -> String {
    fnda::hex(&text.chain_update(jpeg).finalize())
}

fn read_binary<R: Read + Seek>(file: &mut R) -> Option<Vec<u8>> {
    let entries = fnda::read_index_within(file, &mut RepairReport::default(), MAX_TABLE).ok()?;
    let document = entries.iter().find(|e| e.kind == KIND_DOCUMENT)?;
    let entry = entries.iter().find(|e| e.kind == KIND_PREVIEW)?;
    let mut raw = undamaged(file, entry)?;
    let jpeg = raw.split_off(HASH_LEN);
    (raw == document.raw_hash).then_some(jpeg)
}

/// A small section's raw bytes from its data shards as they are, None when any is damaged. An older version may have
/// written the section again in another layout, so any one is taken.
fn undamaged<R: Read + Seek>(file: &mut R, e: &Entry) -> Option<Vec<u8>> {
    let most = (HASH_LEN + MAX_BYTES) as u64;
    // Deflate adds a few bytes per block to what it cannot shrink.
    if !(HASH_LEN as u64..=most).contains(&e.raw_len) || e.stored_len > most + PIECE as u64 {
        return None;
    }
    let (_, end) = fnda::span(e)?;
    if end > file.seek(SeekFrom::End(0)).ok()? {
        return None;
    }
    let shard = u64::from(e.layout.shard_size);
    let data = shard * u64::from(e.layout.data_shards);
    let group = data + shard * u64::from(e.layout.parity_shards);
    let mut stored = Vec::new();
    for g in 0..e.stored_len.div_ceil(data) {
        file.seek(SeekFrom::Start(e.offset + g * group)).ok()?;
        let want = data.min(e.stored_len - g * data);
        if file.by_ref().take(want).read_to_end(&mut stored).ok()? as u64 != want {
            return None;
        }
    }
    let raw = match e.codec {
        CODEC_RAW => stored,
        CODEC_DEFLATE => {
            let mut raw = Vec::new();
            flate2::read::DeflateDecoder::new(&stored[..]).take(e.raw_len + 1).read_to_end(&mut raw).ok()?;
            raw
        }
        _ => return None,
    };
    (raw.len() as u64 == e.raw_len && Blake2b128::digest(&raw).as_slice() == e.raw_hash).then_some(raw)
}

fn read_json<R: Read + Seek>(file: &mut R) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut search = Search::default();
    let mut piece = vec![0u8; PIECE];
    let mut read = 0u64;
    while read < MAX_TEXT {
        let n = file.read(&mut piece).ok()?;
        if n == 0 {
            return None;
        }
        read += n as u64;
        match search.next(&piece[..n]) {
            Found::Nothing => {}
            Found::Geometry => return None,
            Found::Preview(mut rest) => {
                let cap = MAX_BYTES as u64 * 4 / 3 + 256;
                file.by_ref().take(cap.saturating_sub(rest.len() as u64)).read_to_end(&mut rest).ok()?;
                let (of, jpeg) = split(&rest)?.0;
                return (of == sum(search.hasher, &jpeg)).then_some(jpeg);
            }
        }
    }
    None
}

enum Found {
    Nothing,
    Geometry,
    /// What was read past the key's colon.
    Preview(Vec<u8>),
}

/// Hashes the document's text up to the preview key, piece by piece. A JSON text value cannot hold a raw line end, so
/// a key at the start of a line is never inside one, and one at another depth fails the hash.
#[derive(Default)]
struct Search {
    hasher: Blake2b128,
    held: Vec<u8>,
}

impl Search {
    fn next(&mut self, piece: &[u8]) -> Found {
        let (preview, geometry) = (preview_start(), format!("\n  \"{EMBEDDED_GEOMETRY_KEY}\": {{"));
        self.held.extend_from_slice(piece);
        let mut at = 0;
        while let Some(line) = self.held[at..].iter().position(|b| *b == b'\n').map(|i| i + at) {
            let rest = &self.held[line..];
            if rest.starts_with(geometry.as_bytes()) {
                return Found::Geometry;
            }
            if line > 0 && self.held[line - 1] == b',' && rest.starts_with(preview.as_bytes()) {
                self.hasher.update(&self.held[..line - 1]);
                return Found::Preview(self.held.split_off(line + preview.len()));
            }
            at = line + 1;
        }
        // The longest key and the comma before it may still be cut in two.
        let done = self.held.len().saturating_sub(preview.len().max(geometry.len()) + 1);
        self.hasher.update(&self.held[..done]);
        self.held.drain(..done);
        Found::Nothing
    }
}

/// How the line of the key starts, up to its value.
fn preview_start() -> String {
    format!("\n  \"{PREVIEW_KEY}\": ")
}

/// The hash and the picture of the value `text` starts with, and the text behind it. None when something other than
/// the geometry or the end follows: an older version, which does not know the key, added that behind it.
fn split(text: &[u8]) -> Option<((String, Vec<u8>), &[u8])> {
    #[derive(serde::Deserialize)]
    struct Value {
        of: String,
        jpeg: String,
    }
    // Neither the hash nor base64 has a brace in it.
    let end = text.iter().position(|b| *b == b'}')? + 1;
    let value: Value = serde_json::from_slice(&text[..end]).ok()?;
    let behind = &text[end..];
    let next = behind.trim_ascii_start();
    let geometry = format!("\"{EMBEDDED_GEOMETRY_KEY}\"");
    let last = next.first() == Some(&b'}')
        || next.strip_prefix(b",").is_some_and(|n| n.trim_ascii_start().starts_with(geometry.as_bytes()));
    if !last {
        return None;
    }
    Some(((value.of, base64::engine::general_purpose::STANDARD.decode(value.jpeg).ok()?), behind))
}

/// A readable document without its picture, None when it has none this version wrote that is still whole, or when
/// geometry follows it. Spares an open the second parse a key costs that is lifted out of the parsed document.
pub(crate) fn cut(text: &str) -> Option<String> {
    let at = text.find(&format!(",{}", preview_start()))?;
    let value = &text.as_bytes()[at + 1 + preview_start().len()..];
    let ((of, jpeg), behind) = split(value)?;
    let end = behind.trim_ascii() == b"}" && of == sum(Blake2b128::new_with_prefix(&text[..at]), &jpeg);
    end.then(|| format!("{}\n}}\n", &text[..at]))
}

/// A readable document that is no longer valid text without its picture, as the damage may be in there alone.
pub(crate) fn cut_broken(text: &[u8]) -> Option<String> {
    let find = |from: usize, what: &str| text[from..].windows(what.len()).position(|w| w == what.as_bytes());
    let at = find(0, &format!(",{}", preview_start()))?;
    let (mut out, rest) = match find(at, &format!("\n  \"{EMBEDDED_GEOMETRY_KEY}\": {{")) {
        Some(geometry) => ([&text[..at], b","].concat(), at + geometry),
        None => (text[..at].to_vec(), text.iter().rposition(|b| *b == b'}')?),
    };
    // Older writers can append history after a picture. Never discard it as part of the damage.
    if may_have_versions(text.get(at..rest)?) {
        return None;
    }
    out.extend_from_slice(&text[rest..]);
    String::from_utf8(out).ok()
}

pub(crate) fn may_have_versions(text: &[u8]) -> bool {
    text.split(|&byte| byte == b'"').skip(1).any(|key| {
        key == b"versions"
            || (key.len() <= 6 * "versions".len()
                && key.contains(&b'\\')
                && serde_json::from_slice::<String>(&[b"\"", key, b"\""].concat()).is_ok_and(|s| s == "versions"))
    })
}
