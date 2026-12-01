//! Screens move onto the kit (docs/ui-kit.md, phase 2). This counts the raw pixel literals, `px(12.)` and the
//! `rounded(px(..))` and `text_size(px(..))` built on it, outside the kit and the theme. Moving a screen onto the
//! kit lowers it, so lower [`LIMIT`] with it. A new literal fails here: use a token or a kit component instead.

use std::path::Path;

const LIMIT: usize = 466;

fn literals(src: &str) -> usize {
    let b = src.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while let Some(k) = src[i..].find("px(") {
        let at = i + k;
        i = at + 3;
        if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
            continue;
        }
        let rest = src[i..].trim_start();
        if rest.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
            n += 1;
        }
    }
    n
}

fn walk(dir: &Path, total: &mut usize, per: &mut Vec<(String, usize)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "ui" && name != "theme" {
                walk(&p, total, per);
            }
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            let n = literals(&std::fs::read_to_string(&p).unwrap());
            *total += n;
            if n > 0 {
                per.push((p.display().to_string(), n));
            }
        }
    }
}

#[test]
fn counts_the_pixel_forms() {
    assert_eq!(literals("px(4.) px( -2.0) px(.5) rounded(px(R_MD)) spx(3.) px(S_2)"), 3);
}

#[test]
fn raw_pixel_literals_do_not_grow() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut total, mut per) = (0, vec![]);
    walk(&src, &mut total, &mut per);
    per.sort_by(|a, b| b.1.cmp(&a.1));
    assert!(
        total <= LIMIT,
        "{total} raw px literals outside src/ui, the limit is {LIMIT}. Use tokens or the kit. Most: {:?}",
        &per[..per.len().min(8)]
    );
}
