//! The container of a .blend file: blocks of memory as they were saved, each naming a struct of the table that every
//! file carries. Nothing here knows a layout by heart, fields are found by name, and an address or a size that does
//! not fit the file reads as nothing.

use std::collections::HashMap;
use std::io::Read;

/// What a packed file may unpack to.
const MAX_UNPACKED: u64 = 1 << 30;
const MAX_BLOCKS: usize = 8 << 20;
/// Far past any table of structs, whose names are copied for every field that has one.
const MAX_TABLE: usize = 4 << 20;
const MAX_NAME: usize = 256;
const BROKEN: &str = "could not read this .blend file, it is cut off or damaged";

struct Field {
    at: usize,
    /// Of one of its `count` elements.
    size: usize,
    count: usize,
    pointer: bool,
    kind: u16,
}

struct Struct {
    kind: u16,
    size: usize,
    fields: HashMap<String, Field>,
}

struct Block {
    code: [u8; 4],
    layout: usize,
    at: usize,
    len: usize,
    count: usize,
    /// The block of the thing this one belongs to, its own where it is one.
    owner: usize,
}

pub struct File {
    data: Vec<u8>,
    wide: bool,
    /// As in 405 for 4.5.
    pub version: u32,
    types: Vec<String>,
    structs: Vec<Struct>,
    of_type: HashMap<u16, usize>,
    blocks: Vec<Block>,
    /// By owner and address: an address is only good among the blocks of one owner.
    held: HashMap<(usize, u64), usize>,
    owners: HashMap<u64, usize>,
}

/// One struct in the file.
#[derive(Clone, Copy)]
pub struct Rec<'a> {
    file: &'a File,
    layout: usize,
    at: usize,
    owner: usize,
}

fn capped(from: impl Read, out: &mut Vec<u8>) -> Result<(), String> {
    let room = MAX_UNPACKED - out.len() as u64;
    let got = from.take(room + 1).read_to_end(out).map_err(|_| BROKEN)?;
    if got as u64 > room {
        return Err(format!("this .blend file unpacks past {} MiB, too large to import", MAX_UNPACKED >> 20));
    }
    Ok(())
}

pub(super) fn unpacked(data: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    if data.starts_with(&[0x1f, 0x8b]) {
        capped(flate2::read::MultiGzDecoder::new(data.as_slice()), &mut out)?;
        return Ok(out);
    }
    if !data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return Ok(data);
    }
    // Many frames, the last one a table of them that a decoder skips.
    let mut rest = data.as_slice();
    while rest.len() >= 8 {
        let word = |at: usize| u32::from_le_bytes([rest[at], rest[at + 1], rest[at + 2], rest[at + 3]]);
        if word(0) & 0xffff_fff0 == 0x184d_2a50 {
            rest = rest.get(8 + word(4) as usize..).ok_or(BROKEN)?;
            continue;
        }
        let frame = ruzstd::decoding::StreamingDecoder::new(&mut rest).map_err(|_| BROKEN)?;
        capped(frame, &mut out)?;
    }
    Ok(out)
}

fn number(b: &[u8]) -> Option<u64> {
    let mut wide = [0; 8];
    wide.get_mut(..b.len())?.copy_from_slice(b);
    Some(u64::from_le_bytes(wide))
}

/// Reads on through the data, None at its end.
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let b = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(b)
    }

    fn uint(&mut self, n: usize) -> Option<u64> {
        number(self.take(n)?)
    }

    fn size(&mut self, n: usize) -> Option<usize> {
        usize::try_from(self.uint(n)?).ok()
    }

    /// A count of things that take at least `each` bytes, so it never asks for more than the data can hold.
    fn count(&mut self, each: usize) -> Option<usize> {
        self.size(4).filter(|n| *n <= ((self.data.len() - self.at) / each).min(1 << 20))
    }

    fn tag(&mut self, tag: &[u8]) -> Option<()> {
        self.at = self.at.next_multiple_of(4);
        (self.take(4)? == tag).then_some(())
    }

    fn strings(&mut self, tag: &[u8]) -> Option<Vec<String>> {
        self.tag(tag)?;
        let n = self.count(1)?;
        let mut one = || {
            let rest = self.data.get(self.at..)?;
            let len = rest.iter().take(MAX_NAME).position(|&b| b == 0)?;
            self.at += len + 1;
            Some(String::from_utf8_lossy(&rest[..len]).into_owned())
        };
        (0..n).map(|_| one()).collect()
    }
}

/// `*next`, `size[3]` and `mat[4][4]` as the bare name, whether it points and how many it holds.
fn declared(name: &str) -> Option<(String, bool, usize)> {
    let pointer = name.starts_with(['*', '(']);
    let mut parts = name.split('[');
    let bare = parts.next()?.trim_start_matches(['*', '(']);
    let bare = bare.split(')').next()?.to_string();
    let count = parts.try_fold(1usize, |n, p| n.checked_mul(p.strip_suffix(']')?.parse().ok()?))?;
    Some((bare, pointer, count))
}

type Table = (Vec<String>, Vec<Struct>);

fn table(data: &[u8], pointer: usize) -> Option<Table> {
    let mut c = Cursor { data, at: 0 };
    c.tag(b"SDNA")?;
    let names = c.strings(b"NAME")?;
    let types = c.strings(b"TYPE")?;
    c.tag(b"TLEN")?;
    let sizes: Vec<usize> = (0..types.len()).map(|_| c.size(2)).collect::<Option<_>>()?;
    c.tag(b"STRC")?;
    let mut structs = Vec::new();
    for _ in 0..c.count(4)? {
        let kind = c.uint(2)? as u16;
        let size = *sizes.get(usize::from(kind))?;
        let mut fields = HashMap::new();
        let mut at = 0usize;
        for _ in 0..c.uint(2)? {
            let (kind, name) = (c.uint(2)? as u16, c.size(2)?);
            let (name, points, count) = declared(names.get(name)?)?;
            let one = if points { pointer } else { *sizes.get(usize::from(kind))? };
            let end = at.checked_add(one.checked_mul(count)?)?;
            fields.insert(name, Field { at, size: one, count, pointer: points, kind });
            at = end;
        }
        structs.push(Struct { kind, size: size.max(at), fields });
    }
    Some((types, structs))
}

impl File {
    pub fn read(data: Vec<u8>) -> Result<File, String> {
        let data = unpacked(data)?;
        let head = data.get(..12).filter(|h| h.starts_with(b"BLENDER")).ok_or("this is not a .blend file")?;
        // Up to 4.x: pointer size, byte order, version. From 5.0: size of the header, pointer size, format, byte
        // order, version.
        let old = matches!(head[7], b'_' | b'-');
        let (wide, format, order, version, from) = if old {
            (head[7] == b'-', &b"00"[..], head[8], data.get(9..12), 12)
        } else {
            (true, &head[10..12], *data.get(12).unwrap_or(&0), data.get(13..17), 17)
        };
        if format > &b"01"[..] {
            return Err("this .blend file has a newer layout than this version reads".into());
        }
        if order != b'v' {
            return Err(
                "this .blend file was saved on a big endian machine, open it in the app that made it and save it again"
                    .into(),
            );
        }
        let version = version.and_then(|v| std::str::from_utf8(v).ok()?.parse().ok()).ok_or(BROKEN)?;
        let mut file = File {
            data: Vec::new(),
            wide,
            version,
            types: Vec::new(),
            structs: Vec::new(),
            of_type: HashMap::new(),
            blocks: Vec::new(),
            held: HashMap::new(),
            owners: HashMap::new(),
        };
        file.scan(&data, from, format == b"01").ok_or(BROKEN)?;
        let dna = file.blocks.iter().find(|b| &b.code == b"DNA1" && b.len <= MAX_TABLE).ok_or(BROKEN)?;
        let pointer = if wide { 8 } else { 4 };
        (file.types, file.structs) = table(&data[dna.at..dna.at + dna.len], pointer).ok_or(BROKEN)?;
        file.of_type = file.structs.iter().enumerate().map(|(i, s)| (s.kind, i)).collect();
        file.data = data;
        Ok(file)
    }

    fn scan(&mut self, data: &[u8], from: usize, long: bool) -> Option<()> {
        let mut c = Cursor { data, at: from };
        loop {
            let code: [u8; 4] = c.take(4)?.try_into().ok()?;
            let (layout, address, len, count);
            if long {
                (layout, address, len, count) = (c.size(4)?, c.uint(8)?, c.size(8)?, c.size(8)?);
            } else {
                len = c.size(4)?;
                address = c.uint(if self.wide { 8 } else { 4 })?;
                (layout, count) = (c.size(4)?, c.size(4)?);
            }
            if &code == b"ENDB" {
                return Some(());
            }
            let at = c.at;
            c.take(len)?;
            if self.blocks.len() >= MAX_BLOCKS {
                return None;
            }
            let here = self.blocks.len();
            let owner = if &code == b"DATA" { self.blocks.last().map_or(here, |b| b.owner) } else { here };
            if address != 0 {
                self.held.entry((owner, address)).or_insert(here);
                if owner == here {
                    self.owners.entry(address).or_insert(here);
                }
            }
            self.blocks.push(Block { code, layout, at, len, count, owner });
        }
    }

    fn block(&self, owner: usize, address: u64) -> Option<&Block> {
        self.held.get(&(owner, address)).or_else(|| self.owners.get(&address)).map(|&i| &self.blocks[i])
    }

    fn rec(&self, b: &Block, i: usize) -> Option<Rec<'_>> {
        let size = self.structs.get(b.layout).map(|s| s.size).filter(|&n| n > 0)?;
        let at = i.checked_mul(size)?;
        (at.checked_add(size)? <= b.len).then_some(Rec { file: self, layout: b.layout, at: b.at + at, owner: b.owner })
    }

    /// The structs of every block with this code.
    pub fn all(&self, code: &'static [u8; 4]) -> impl Iterator<Item = Rec<'_>> {
        self.blocks.iter().filter(move |b| b.code == *code).filter_map(|b| self.rec(b, 0))
    }
}

fn until_nul(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

impl<'a> Rec<'a> {
    /// The bytes an address in this struct leads to.
    pub fn bytes(self, address: u64) -> Option<&'a [u8]> {
        self.file.block(self.owner, address).map(|b| &self.file.data[b.at..b.at + b.len])
    }

    /// The struct at an address, whichever it is.
    pub fn anything(self, address: u64) -> Option<Rec<'a>> {
        self.file.rec(self.file.block(self.owner, address)?, 0)
    }

    pub fn at(self, address: u64, kind: &str) -> Option<Rec<'a>> {
        self.run(address, kind, 1).into_iter().next()
    }

    /// `n` structs one after another, fewer where the file holds fewer.
    pub fn run(self, address: u64, kind: &str, n: usize) -> Vec<Rec<'a>> {
        let Some(b) = self.file.block(self.owner, address) else { return Vec::new() };
        (0..n.min(b.count)).map_while(|i| self.file.rec(b, i)).filter(|r| r.kind() == kind).collect()
    }

    pub fn name_at(self, address: u64) -> String {
        self.bytes(address).map(until_nul).unwrap_or_default()
    }

    /// The addresses in a list of them.
    pub fn pointers(self, address: u64) -> Vec<u64> {
        let size = if self.file.wide { 8 } else { 4 };
        self.bytes(address).map_or_else(Vec::new, |b| b.chunks_exact(size).filter_map(number).collect())
    }

    pub fn kind(self) -> &'a str {
        let kind = self.file.structs[self.layout].kind;
        self.file.types.get(usize::from(kind)).map_or("", String::as_str)
    }

    pub fn id(self) -> usize {
        self.at
    }

    fn field(self, name: &str) -> Option<&'a Field> {
        self.file.structs[self.layout].fields.get(name)
    }

    /// Where a field stands in the unpacked file.
    #[cfg(test)]
    pub fn spot(self, name: &str) -> std::ops::Range<usize> {
        let f = self.field(name).unwrap();
        let at = self.at + f.at;
        at..at + f.size * f.count
    }

    fn element(self, f: &Field, i: usize) -> Option<&'a [u8]> {
        let at = self.at + f.at + i * f.size;
        (i < f.count).then(|| self.file.data.get(at..at + f.size))?
    }

    fn one(self, f: &Field, i: usize) -> Option<f64> {
        let b = self.element(f, i).filter(|_| !f.pointer)?;
        let n = number(b);
        Some(match self.file.types.get(usize::from(f.kind))?.as_str() {
            "float" => f64::from(f32::from_le_bytes(b.try_into().ok()?)),
            "double" => f64::from_le_bytes(b.try_into().ok()?),
            "char" | "int8_t" => f64::from(n? as u8 as i8),
            "short" => f64::from(n? as u16 as i16),
            "int" => f64::from(n? as u32 as i32),
            "int64_t" => n? as i64 as f64,
            _ => n? as f64,
        })
    }

    pub fn num(self, name: &str) -> Option<f64> {
        self.one(self.field(name)?, 0)
    }

    pub fn int(self, name: &str) -> i64 {
        self.num(name).map_or(0, |v| v as i64)
    }

    pub fn nums<const N: usize>(self, name: &str) -> Option<[f64; N]> {
        let f = self.field(name)?;
        let mut out = [0.0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = self.one(f, i).filter(|v| v.is_finite())?;
        }
        Some(out)
    }

    pub fn text(self, name: &str) -> String {
        let bytes = self
            .field(name)
            .filter(|f| !f.pointer)
            .and_then(|f| self.file.data.get(self.at + f.at..self.at + f.at + f.size * f.count));
        bytes.map(until_nul).unwrap_or_default()
    }

    pub fn pointer(self, name: &str) -> u64 {
        let b = self.field(name).filter(|f| f.pointer).and_then(|f| self.element(f, 0));
        b.and_then(number).unwrap_or(0)
    }

    /// A struct held inside this one.
    pub fn inner(self, name: &str) -> Option<Rec<'a>> {
        let f = self.field(name).filter(|f| !f.pointer)?;
        let layout = *self.file.of_type.get(&f.kind)?;
        let at = self.at + f.at;
        let end = at.checked_add(self.file.structs[layout].size)?;
        (end <= self.file.data.len()).then_some(Rec { file: self.file, layout, at, owner: self.owner })
    }

    pub fn to(self, name: &str, kind: &str) -> Option<Rec<'a>> {
        self.at(self.pointer(name), kind)
    }

    /// Everything on a list of `kind`.
    pub fn list(self, name: &str, kind: &str) -> Vec<Rec<'a>> {
        let mut out = Vec::new();
        let mut next = self.inner(name).map_or(0, |l| l.pointer("first"));
        while let Some(r) = self.at(next, kind) {
            // A list that bites its tail ends where every block was seen.
            if out.len() > self.file.blocks.len() {
                break;
            }
            out.push(r);
            next = r.pointer("next");
        }
        out
    }

    /// The name of an object, a mesh or a material without the two letters of its sort.
    pub fn title(self) -> String {
        let name = self.inner("id").map(|id| id.text("name")).unwrap_or_default();
        name.chars().skip(2).collect()
    }
}
