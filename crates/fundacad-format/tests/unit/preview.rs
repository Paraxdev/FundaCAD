use fundacad_format::container::{hash_bytes, open_document_full, write_container};
use fundacad_format::fnda::*;
use fundacad_format::json_doc::{read_json_document, write_json_document};
use fundacad_format::preview::{self, MAX_BYTES};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const DOC: &str = "{\n  \"version\": 11,\n  \"parameters\": {\n    \"w\": 0.1\n  },\n  \"features\": []\n}";

fn tmpdir(tag: &str) -> PathBuf {
    let mut b = [0u8; 8];
    getrandom::getrandom(&mut b).unwrap();
    let d = std::env::temp_dir().join(format!("fundacad_preview_{tag}_{}", u64::from_le_bytes(b)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn jpeg(len: usize) -> Vec<u8> {
    let noise = (0..len as u32).map(|i| (i.wrapping_mul(2654435761) >> 19) as u8);
    [0xFF, 0xD8, 0xFF].into_iter().chain(noise).take(len).collect()
}

fn blobs(dir: &Path, len: usize) -> BTreeMap<String, PathBuf> {
    if len == 0 {
        return BTreeMap::new();
    }
    let data = jpeg(len);
    let path = dir.join("blob.bin");
    std::fs::write(&path, &data).unwrap();
    BTreeMap::from([(hash_bytes(&data), path)])
}

fn write_file(path: &Path, doc: &str, blobs: &BTreeMap<String, PathBuf>, jpeg: Option<&[u8]>) {
    if path.extension().unwrap() == "fundab" {
        write_container(path, doc, blobs, &BTreeMap::new(), &[], jpeg, "t").unwrap();
    } else {
        write_json_document(path, doc, blobs, jpeg).unwrap();
    }
}

fn shown(path: &Path) -> Option<Vec<u8>> {
    preview::read(&mut std::fs::File::open(path).unwrap())
}

fn read_text(text: &str) -> Option<Vec<u8>> {
    preview::read(&mut Cursor::new(text.as_bytes()))
}

fn value(json: &str) -> serde_json::Value {
    serde_json::from_str(json).unwrap()
}

#[test]
fn both_formats_give_the_picture_back_and_open_to_the_document_without_it() {
    let dir = tmpdir("rt");
    for ext in ["funda", "fundab"] {
        for geometry in [0, 90_000] {
            let blobs = blobs(&dir, geometry);
            for len in [1000, 40_000, MAX_BYTES] {
                let path = dir.join(format!("part.{ext}"));
                write_file(&path, DOC, &blobs, Some(&jpeg(len)));
                assert_eq!(shown(&path), Some(jpeg(len)), "{ext} {geometry} {len}");
                let opened = open_document_full(&path, &dir.join("store"), Some(&dir.join("carry"))).unwrap();
                assert_eq!(value(&opened.document), value(DOC));
                assert!(opened.carried.is_empty(), "a save writes a picture of its own");
                assert!(ext == "funda" || verify(&path).unwrap() == RepairReport::default());
            }
            let path = dir.join(format!("without.{ext}"));
            for left_out in [None, Some(jpeg(MAX_BYTES + 1)), Some(b"no picture".to_vec())] {
                write_file(&path, DOC, &blobs, left_out.as_deref());
                assert_eq!(shown(&path), None);
            }
        }
    }
}

#[test]
fn a_key_cut_in_two_by_the_pieces_a_file_is_read_in_is_found() {
    let dir = tmpdir("pieces");
    let path = dir.join("part.funda");
    let around = 64 * 1024 - DOC.len();
    for pad in around - 40..around + 5 {
        let doc = DOC.replace("[]", &format!("[\n    \"{}\"\n  ]", "x".repeat(pad)));
        write_file(&path, &doc, &BTreeMap::new(), Some(&jpeg(500)));
        assert_eq!(shown(&path), Some(jpeg(500)), "{pad}");
    }
}

/// What a version that does not know the key does with it: it stays a part of the document, and a save writes the
/// whole document again.
fn older_save(path: &Path, edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> String {
    let mut doc = value(&std::fs::read_to_string(path).unwrap());
    edit(doc.as_object_mut().unwrap());
    serde_json::to_string_pretty(&doc).unwrap() + "\n"
}

#[test]
fn a_readable_document_an_older_version_changed_shows_no_wrong_picture() {
    let dir = tmpdir("older");
    let path = dir.join("part.funda");
    write_file(&path, DOC, &BTreeMap::new(), Some(&jpeg(500)));
    assert_eq!(read_text(&older_save(&path, |_| {})), Some(jpeg(500)), "nothing changed");
    let changed = older_save(&path, |d| d["parameters"]["w"] = 7.into());
    assert_eq!(read_text(&changed), None);
    let added = older_save(&path, |d| {
        d.insert("materials".into(), serde_json::json!([]));
    });
    assert_eq!(read_text(&added), None, "added behind the picture, the text before it is the same");
    for text in [changed, added] {
        std::fs::write(&path, &text).unwrap();
        let opened = value(&read_json_document(&path, &dir.join("store")).unwrap());
        let mut want = value(&text);
        want.as_object_mut().unwrap().remove("preview");
        assert_eq!(opened, want);
    }
}

#[test]
fn a_binary_document_an_older_version_changed_shows_no_wrong_picture() {
    let dir = tmpdir("carried");
    let path = dir.join("part.fundab");
    write_file(&path, DOC, &BTreeMap::new(), Some(&jpeg(9000)));
    let kept = read_section_of_kind(&path, KIND_PREVIEW).unwrap().unwrap();
    // An older version keeps the section as one it does not know, in whatever layout it uses for those.
    let again = |doc: &str| {
        let cbor = json_to_cbor(doc).unwrap();
        let none = BTreeMap::new();
        let mut sections = document_sections(&[0xA0], &cbor, &none, &none, &[]);
        let layout = Layout { shard_size: 512, data_shards: 3, parity_shards: 2 };
        sections.push(SectionSpec { kind: KIND_PREVIEW, name: "preview".into(), source: Source::Bytes(&kept), layout });
        let mut out = Cursor::new(Vec::new());
        write(&mut out, &sections).unwrap();
        preview::read(&mut out)
    };
    assert_eq!(again(DOC), Some(jpeg(9000)));
    assert_eq!(again(&DOC.replace("0.1", "0.2")), None);

    let json = dir.join("part.funda");
    write_file(&json, DOC, &BTreeMap::new(), Some(&jpeg(500)));
    let inside = json_to_cbor(&std::fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(value(&cbor_to_json(&inside).unwrap()), value(DOC), "a .funda an older version saved as .fundab");
}

struct Counting(std::fs::File, u64);

impl Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1 += n as u64;
        Ok(n)
    }
}

impl Seek for Counting {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

#[test]
fn the_geometry_of_a_large_file_is_not_read() {
    let dir = tmpdir("large");
    let blobs = blobs(&dir, 12 << 20);
    for ext in ["funda", "fundab"] {
        let path = dir.join(format!("part.{ext}"));
        for picture in [None, Some(jpeg(40_000))] {
            write_file(&path, DOC, &blobs, picture.as_deref());
            let mut file = Counting(std::fs::File::open(&path).unwrap(), 0);
            assert_eq!(preview::read(&mut file), picture);
            assert!(file.1 < 1 << 20, "{ext} read {}", file.1);
        }
    }
}

#[test]
fn a_broken_file_gives_the_true_picture_or_none() {
    let dir = tmpdir("broken");
    for ext in ["funda", "fundab"] {
        let path = dir.join(format!("part.{ext}"));
        write_file(&path, DOC, &blobs(&dir, 200), Some(&jpeg(300)));
        let whole = std::fs::read(&path).unwrap();
        let check = |bytes: Vec<u8>, what: String| {
            let got = preview::read(&mut Cursor::new(bytes));
            assert!(got.is_none_or(|p| p == jpeg(300)), "{ext} {what}");
        };
        for cut in 0..whole.len() {
            check(whole[..cut].to_vec(), format!("cut at {cut}"));
        }
        for at in 0..whole.len() {
            let mut bytes = whole.clone();
            bytes[at] ^= 0x41;
            check(bytes, format!("changed at {at}"));
        }
    }
    let endless = format!("{},\n  \"preview\": {{ \"of\": \"", &DOC[..DOC.len() - 2]) + &"A".repeat(4 << 20);
    assert_eq!(read_text(&endless), None);
    assert_eq!(read_text(&"\n,".repeat(17 << 20)), None);
    assert_eq!(read_text(""), None);
}

#[test]
fn a_broken_picture_cannot_hide_versions_an_older_writer_appended_after_it() {
    let dir = tmpdir("versions-after-picture");
    let path = dir.join("part.funda");
    let bytes = br#"{"features":[],
  "preview": {broken},
  "versions": {"versions":[{"id":"plate"}]}}"#;
    std::fs::write(&path, bytes).unwrap();
    assert!(!fundacad_format::container::keeps_versions(&path, None, true));
    let escaped = br#"{"features":[],
  "preview": {broken},
  "ver\u0073ions": {"ver\u0073ions":[{"id":"plate"}]}}"#;
    std::fs::write(&path, escaped).unwrap();
    assert!(!fundacad_format::container::keeps_versions(&path, None, true));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_document_opens_whole_whatever_is_broken_in_its_picture() {
    let dir = tmpdir("opens");
    for geometry in [0, 200] {
        let blobs = blobs(&dir, geometry);
        let path = dir.join("part.funda");
        write_file(&path, DOC, &blobs, Some(&jpeg(30)));
        let whole = std::fs::read(&path).unwrap();
        let find = |what: &[u8]| whole.windows(what.len()).position(|w| w == what).unwrap();
        let start = find(b"\"preview\": ") + b"\"preview\": ".len();
        let end = start + whole[start..].iter().position(|b| *b == b'}').unwrap() + 1;
        for at in start..end {
            for bad in [b'"', b'\\', b'\n', b'{', b'}', b'!', 0, 0xFF] {
                let mut bytes = whole.clone();
                bytes[at] = bad;
                std::fs::write(&path, &bytes).unwrap();
                let store = dir.join("store");
                let _ = std::fs::remove_dir_all(&store);
                let opened = read_json_document(&path, &store).unwrap_or_else(|e| panic!("{bad} at {at}: {e}"));
                assert_eq!(serde_json::from_str::<serde_json::Value>(&opened).ok(), Some(value(DOC)), "{bad} at {at}");
                assert!(fundacad_format::container::keeps_versions(&path, None, true), "{bad} at {at}");
                assert!(blobs.keys().all(|h| store.join(format!("{h}.bbrep")).exists()), "{bad} at {at}");
            }
        }
    }

    let path = dir.join("part.fundab");
    write_file(&path, DOC, &BTreeMap::new(), Some(&jpeg(300)));
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]).unwrap();
    bytes[at..at + 300].fill(0);
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(shown(&path), None);
    let opened = open_document_full(&path, &dir.join("store"), Some(&dir.join("carry"))).unwrap();
    assert_eq!(value(&opened.document), value(DOC));
}
