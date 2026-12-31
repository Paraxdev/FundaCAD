use gpui::AssetSource as _;

use super::*;
use crate::assets::Assets;

fn actions(label: &str) -> Vec<&'static str> {
    leaves(group(label).unwrap()).iter().map(|t| t.action).collect()
}

#[test]
fn the_rail_has_seven_categories_after_sketch() {
    let labels: Vec<&str> = MODEL.iter().map(|g| g.label).collect();
    assert_eq!(labels, ["Create", "Modify", "Combine", "Transform", "Assemble", "Inspect", "Insert"]);
    assert!(group("Print").is_none());
    assert_eq!(&actions("Create")[..7], ["extrude", "revolve", "sweep", "pipe", "loft", "rib", "web"]);
    assert_eq!(
        actions("Modify"),
        [
            "presspull",
            "fillet",
            "chamfer",
            "shell",
            "draft",
            "offset-face",
            "fill-surface",
            "thicken",
            "hole",
            "thread",
            "text-on-face",
            "emboss",
            "texture"
        ]
    );
    assert_eq!(actions("Combine"), ["boolean-union", "boolean-subtract", "boolean-intersect", "split", "separate"]);
    assert_eq!(&actions("Transform")[..3], ["move", "scale", "mirror"]);
    assert_eq!(actions("Assemble"), ["joint", "mechanism", "parameters"]);
    assert_eq!(
        &actions("Insert")[..5],
        ["import", "insert-document", "insert-reference-image", "fasteners", "standard-thread"]
    );
}

#[test]
fn no_flyout_runs_long_and_gaps_only_sit_between_cards() {
    for g in MODEL {
        let rows = g.items.iter().filter(|i| !matches!(i, Item::Gap)).count();
        assert!(rows <= 11, "{} has {rows} rows", g.label);
        assert!(!matches!(g.items.first(), Some(Item::Gap)) && !matches!(g.items.last(), Some(Item::Gap)));
        assert!(!g.items.windows(2).any(|w| matches!(w, [Item::Gap, Item::Gap])), "{}", g.label);
        for i in g.items {
            if let Item::Family { children, .. } = i {
                assert!(children.len() >= 2 && children.len() <= 8, "{}", g.label);
            }
        }
    }
}

#[test]
fn every_tool_sits_in_one_place_only() {
    let mut all: Vec<&str> = MODEL.iter().flat_map(leaves).map(|t| t.action).collect();
    all.push(SKETCH.action);
    let n = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), n, "a tool listed twice");
}

#[test]
fn every_tool_this_lane_built_is_on_the_rail() {
    let mut all: Vec<&str> = MODEL.iter().flat_map(leaves).map(|t| t.action).collect();
    all.push(SKETCH.action);
    let missing: Vec<&str> =
        crate::tools::TOOLS.iter().map(|t| t.id).filter(|id| *id != "primitive" && !all.contains(id)).collect();
    assert!(missing.is_empty(), "not on the rail: {missing:?}");
}

#[test]
fn every_glyph_is_in_the_icon_pack() {
    let missing: Vec<&str> = MODEL
        .iter()
        .flat_map(leaves)
        .map(|t| t.glyph)
        .filter(|g| Assets.load(&crate::ui::icon_path(g)).ok().flatten().is_none())
        .collect();
    assert!(missing.is_empty(), "missing icons: {missing:?}");
}

#[test]
fn the_plugin_rail_glyphs_ship_both_theme_layers() {
    for tool in MODEL.iter().flat_map(leaves).chain(PRINT.iter().copied()) {
        if tool.glyph.contains('/') {
            let path = crate::ui::icon_path(tool.glyph);
            assert!(crate::assets::ships(&path), "missing {path}");
            let accent = crate::ui::accent_path(&path).unwrap();
            assert!(crate::assets::ships(&accent), "missing {accent}");
        }
    }
}

#[test]
fn every_label_is_a_catalog_line_and_a_tool_reads_as_its_table_entry() {
    let english = |key: &str| crate::i18n::english(key, &[]);
    let mut keys: Vec<&str> = MODEL.iter().map(|g| g.heading).collect();
    for g in MODEL {
        for i in g.items {
            if let Item::Family { label, .. } = i {
                keys.push(label);
            }
        }
        keys.extend(leaves(g).iter().map(|t| t.label));
    }
    let missing: Vec<&&str> = keys.iter().filter(|k| english(k) == **k).collect();
    assert!(missing.is_empty(), "no English line: {missing:?}");
    for item in MODEL.iter().flat_map(leaves) {
        if let Some(tool) = crate::tools::TOOLS.iter().find(|t| t.id == item.action) {
            assert_eq!(item.label, tool.label, "{}", item.action);
        }
    }
    let construct = leaves(group("Create").unwrap());
    let named = |action: &str| english(construct.iter().find(|t| t.action == action).unwrap().label);
    assert_eq!(named("plane-points"), "Plane, 3 Pts");
    assert_eq!(named("plane-two-edges"), "Plane, 2 Edges");
    assert_eq!(named("axis-planes"), "Axis, 2 Planes");
}
