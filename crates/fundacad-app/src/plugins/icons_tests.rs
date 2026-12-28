use std::path::PathBuf;

use gpui::AssetSource as _;

use super::*;

const PLAIN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path fill-opacity="0.5" d="M4 4h16v16H4z"/></svg>"#;

fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("funda-icons-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("icons")).unwrap();
    for (n, text) in files {
        std::fs::write(dir.join("icons").join(n), text).unwrap();
    }
    dir
}

#[test]
fn every_generated_icon_passes_the_check_a_package_is_held_to() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
    let packs = ["app", "drawings", "gears", "organic", "printing", "screws", "texture", "toolbox"];
    let mut seen = 0;
    for pack in packs {
        for e in std::fs::read_dir(root.join(pack)).unwrap().flatten() {
            let svg = std::fs::read_to_string(e.path()).unwrap();
            assert_eq!(check(&svg), Ok(()), "{}", e.path().display());
            seen += 1;
        }
    }
    assert!(seen > 250, "{seen}");
}

#[test]
fn only_paths_in_one_color_get_through() {
    assert_eq!(check(PLAIN), Ok(()));
    assert_eq!(check(&PLAIN.replace("/>", "></path>")), Ok(()));
    for bad in [
        String::new(),
        "<svg".into(),
        PLAIN.replace("</svg>", ""),
        PLAIN.replace("24 24\"", "48 48\""),
        PLAIN.replace("currentColor", "#fff"),
        PLAIN.replace("<path", "<image"),
        PLAIN.replace("<path ", "<path fill=\"red\" "),
        PLAIN.replace("<path ", "<path style=\"fill:url(#a)\" "),
        PLAIN.replace("<path ", "<path onclick=\"x\" "),
        PLAIN.replace("M4 4", "&#77;4 4"),
        PLAIN.replace("<svg ", "<svg onload=\"x\" "),
        PLAIN.replace("0.5", "1.5"),
        PLAIN.replace("<path", "<!-- a --><path"),
        PLAIN.replace("<path", "<script>x</script><path"),
        PLAIN.replace("</svg>", "text</svg>"),
        format!("<!DOCTYPE svg>{PLAIN}"),
        format!("{PLAIN}{PLAIN}"),
    ] {
        assert!(check(&bad).is_err(), "{bad}");
    }
}

#[test]
fn a_package_icon_is_served_with_its_accent_and_a_refused_file_is_left_out() {
    let dir = package(
        "served",
        &[
            ("icon.svg", PLAIN),
            ("icon.accent.svg", PLAIN),
            ("bad.svg", "<svg/>"),
            ("odd name.svg", PLAIN),
            ("big.svg", &PLAIN.replace("z\"", &format!("z{}\"", " ".repeat(25 * 1024)))),
            ("notes.txt", "x"),
        ],
    );
    let own = Own::read(&dir);
    let name = own.icon("icon").unwrap();
    for gone in ["bad", "odd name", "big", "icon.accent", "notes"] {
        assert_eq!(own.icon(gone), None, "{gone}");
    }
    let path = crate::ui::icon_path(&name);
    let accent = crate::ui::accent_path(&path).unwrap();
    assert!(crate::assets::ships(&path) && crate::assets::ships(&accent));
    assert_eq!(crate::assets::Assets.load(&path).unwrap().unwrap(), PLAIN.as_bytes());

    std::fs::write(dir.join("icons/icon.svg"), PLAIN.replace("0.5", "0.6")).unwrap();
    assert_ne!(Own::read(&dir).icon("icon").unwrap(), name, "GPUI caches by path, so changed icons need a new one");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_form_takes_the_icon_it_names_then_its_type_then_the_packages_glyph() {
    let dir = package("glyph", &[("knurl.svg", PLAIN), ("glyph.svg", PLAIN), ("cut.svg", PLAIN)]);
    let own = Own::read(&dir);
    let stem = |s: Option<String>| s.map(|s| s.rsplit('/').next().unwrap().to_owned());
    assert_eq!(stem(own.glyph(Some("cut"), "knurl")).as_deref(), Some("cut"));
    assert_eq!(stem(own.glyph(None, "knurl")).as_deref(), Some("knurl"));
    assert_eq!(stem(own.glyph(None, "other")).as_deref(), Some("glyph"));
    assert_eq!(own.glyph(Some("toolbox/teardrop"), "knurl"), None, "that one is the app's");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_mark_of_a_bundled_plugin_is_an_icon_the_app_ships() {
    for (id, icon) in BUNDLED.iter().chain(&[("Someone.Else", GENERIC)]) {
        assert_eq!(mark(id), *icon);
        assert!(crate::assets::ships(&crate::ui::icon_path(icon)), "{icon}");
    }
}

#[test]
fn a_form_without_a_drawable_icon_shows_the_generic_one() {
    let read = |name: &str, glyph: &str, files: &[(&str, &str)]| {
        let dir = package(name, files);
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        let ty = format!("icontest{name}");
        let json = format!(r#"{{"type": "column", "id": "n", "label": "n", "form": {{{glyph}}}, "children": []}}"#);
        std::fs::write(dir.join(format!("ui/{ty}.json")), json).unwrap();
        let kind = crate::plugins::forms::read(&dir, &[ty], "en").remove(0).unwrap();
        let _ = std::fs::remove_dir_all(dir);
        kind.glyph.to_string()
    };
    assert_eq!(read("none", "", &[]), GENERIC);
    assert_eq!(read("missing", r#""glyph": "nowhere""#, &[]), GENERIC);
    assert_eq!(read("shipped", r#""glyph": "toolbox/teardrop""#, &[]), "toolbox/teardrop");
    assert!(read("own", "", &[("icon.svg", PLAIN)]).starts_with(FOLDER));
}
