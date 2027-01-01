use std::ffi::OsString;
use std::path::PathBuf;

use super::thumbnail::{parse, write, Request, FLAG};
use crate::home::thumbs::{encode, put, stamp};

fn args(a: &[&str]) -> Vec<OsString> {
    a.iter().map(OsString::from).collect()
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-thumbnailer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn only_the_flag_asks_for_a_thumbnail() {
    assert_eq!(parse(&args(&[])), None);
    assert_eq!(parse(&args(&["part.funda"])), None);
    let want = Request { input: "a.funda".into(), output: "a.png".into(), size: 256 };
    assert_eq!(parse(&args(&[FLAG, "a.funda", "a.png"])), Some(Ok(want)));
    let want = Request { input: "a.funda".into(), output: "a.png".into(), size: 128 };
    assert_eq!(parse(&args(&[FLAG, "a.funda", "a.png", "128"])), Some(Ok(want)));
    for bad in [&[FLAG][..], &[FLAG, "a.funda"], &[FLAG, "a.funda", "a.png", "0"], &[FLAG, "a.funda", "a.png", "big"]] {
        assert!(matches!(parse(&args(bad)), Some(Err(_))), "{bad:?}");
    }
}

#[test]
fn writes_homes_picture_scaled_to_fit_and_fails_without_one() {
    let dir = temp("write");
    let cache = dir.join("thumbs");
    let doc = dir.join("bracket.funda");
    std::fs::write(&doc, "{}").unwrap();
    let req = Request { input: doc.clone(), output: dir.join("out.png"), size: 128 };
    assert!(write(Some(&cache), &req).is_err());
    assert!(!req.output.exists());

    let (w, h) = (480, 300);
    let jpeg = encode(&vec![120; (w * h * 4) as usize], w, h).unwrap();
    put(&cache, &doc, &jpeg, stamp(&doc).unwrap()).unwrap();
    write(Some(&cache), &req).unwrap();
    let png = image::open(&req.output).unwrap();
    assert_eq!((png.width(), png.height()), (128, 80));

    let model = serde_json::from_str(r#"{"version":11,"features":[]}"#).unwrap();
    for (name, binary) in [("copy.funda", false), ("copy.fundab", true)] {
        let req = Request { input: dir.join(name), output: dir.join(format!("{name}.png")), size: 128 };
        crate::files::write_pictured(&req.input, binary, &model, None, &[], Some(&jpeg)).unwrap();
        for cache in [None, Some(cache.as_path())] {
            write(cache, &req).unwrap();
            let png = image::open(&req.output).unwrap();
            assert_eq!((png.width(), png.height()), (128, 80), "{name}, a file from elsewhere");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
