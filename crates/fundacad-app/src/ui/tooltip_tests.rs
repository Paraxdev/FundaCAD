use std::path::Path;

// Viewport, prefs and the material dock belong to other work and keep their own tooltips for now.
const SKIP: [&str; 4] = ["ui", "viewport", "prefs", "materials.rs"];

fn direct_tips(src: &str) -> usize {
    src.matches("Tooltip::new(").count()
}

fn walk(dir: &Path, hits: &mut Vec<(String, usize)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if SKIP.contains(&name.as_str()) {
            continue;
        }
        if p.is_dir() {
            walk(&p, hits);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            let n = direct_tips(&std::fs::read_to_string(&p).unwrap());
            if n > 0 {
                hits.push((p.display().to_string(), n));
            }
        }
    }
}

#[test]
fn counts_tooltips_built_in_place() {
    let src = ".tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)) .tooltip(text(a)) \
               .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(\"b\").build(w, cx))";
    assert_eq!(direct_tips(src), 2);
    assert_eq!(direct_tips(".tooltip(crate::ui::tooltip::text(tip)).tooltip(tooltip::text(\"Grid\"))"), 0);
}

#[test]
fn screens_build_tooltips_through_the_shared_helper() {
    let mut hits = vec![];
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut hits);
    hits.sort();
    assert_eq!(hits, Vec::<(String, usize)>::new(), "use crate::ui::tooltip::text, it fades the tip in");
}
