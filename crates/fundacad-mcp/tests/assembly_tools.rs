//! The assembly tools: `edit` for many changes, `interference` once or swept, a feature's `name` on its bodies,
//! and `export` one file per part, laid flat. Spawns the engine.

mod common;

use std::collections::BTreeMap;

use common::Mcp;
use serde_json::{json, Value};

fn session() -> Mcp {
    Mcp::start(&BTreeMap::new(), &std::env::temp_dir())
}

/// A 20 mm block and a pin standing 0.5 mm above it, the pin moved along X
/// by `slide`, and a cube sunk into the block.
fn assembly() -> Vec<Value> {
    vec![
        json!({"op": "param", "name": "slide", "expr": 0}),
        json!({"op": "param", "name": "drop", "expr": 0}),
        json!({"op": "param", "name": "lift", "expr": "10.5 - drop"}),
        json!({"op": "add", "feature": {"type": "box", "length": 20, "width": 20, "height": 10, "name": "Block"}}),
        json!({"op": "add", "feature": {"type": "cylinder", "radius": 3, "height": 10, "name": "Pin"}}),
        json!({"op": "add", "feature": {"type": "move", "dx": "slide", "dz": "lift", "bodies": ["body2"]}}),
    ]
}

#[test]
fn edit_applies_everything_or_nothing_and_build_names_only_what_changed() {
    let mut mcp = session();
    let r = mcp.call("edit", json!({"ops": assembly(), "build": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.starts_with("Applied 6 edits: added bx1 (box), cy1 (cylinder), mv1 (move)"), "{}", r.text);
    assert!(r.text.contains("body1 \"Block\": 20.0 x 20.0 x 10.0 mm"), "{}", r.text);
    assert!(r.text.contains("body2 \"Pin\""), "{}", r.text);
    assert!(!r.text.contains("timeline:"), "{}", r.text);

    // One bad entry and none of the others land.
    let before = mcp.call("doc_get", json!({"features_only": true})).text;
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "add", "feature": {"type": "box", "length": 1, "width": 1, "height": 1}},
            {"op": "update", "id": "nope", "patch": {"height": 5}}
        ]}),
    );
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.starts_with("Edit 2 of 2 (update nope) refused, so none of the 2 was applied"), "{}", r.text);
    assert_eq!(mcp.call("doc_get", json!({"features_only": true})).text, before);

    // A later build lists the body that changed and counts the rest.
    let r = mcp.call("edit", json!({"ops": [{"op": "update", "id": "bx1", "patch": {"height": 12}}], "build": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("updated bx1 (height)"), "{}", r.text);
    assert!(r.text.contains("body1 \"Block\": 20.0 x 20.0 x 12.0 mm"), "{}", r.text);
    assert!(!r.text.contains("body2 \"Pin\""), "{}", r.text);
    assert!(r.text.contains("1 other body unchanged"), "{}", r.text);
    let r = mcp.call("build", json!({}));
    assert_eq!(r.text, "all bodies unchanged (2)");
    let r = mcp.call("build", json!({"full": true}));
    assert_eq!(r.text.lines().filter(|l| l.starts_with("body")).count(), 2, "{}", r.text);

    // Two cuts swapped make the same shape, and it reads as unchanged.
    let r = mcp.call("edit", json!({"ops": [
        {"op": "add", "feature": {"type": "box", "length": 4, "width": 4, "height": 30, "operation": "cut", "targets": ["body1"]}},
        {"op": "add", "feature": {"type": "box", "length": 30, "width": 1, "height": 2, "operation": "cut", "targets": ["body1"]}}
    ], "build": true}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("edit", json!({"ops": [{"op": "move", "id": "bx3", "to": 3}], "build": true}));
    assert!(r.text.contains("all bodies unchanged (2)"), "{}", r.text);

    // A part that only moved reads the same size, so it says it moved.
    let r = mcp.call("edit", json!({"ops": [{"op": "param", "name": "slide", "expr": 4}], "build": true}));
    assert!(r.text.contains("body2 \"Pin\"") && r.text.contains("(moved or reshaped, same size)"), "{}", r.text);
    assert!(r.text.contains("1 other body unchanged"), "{}", r.text);

    // feature_update says what changed, not the whole feature.
    let r = mcp.call("feature_update", json!({"id": "bx1", "patch": {"height": 10}}));
    assert_eq!(r.text, "Updated bx1 (box): height = 10. 5 features in the timeline.");
}

/// A 10 mm cube from the origin as STL text: wound inside out, or its top left off.
fn cube_stl(inside_out: bool, open: bool) -> String {
    let q = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [0, 0, 10], [10, 0, 10], [10, 10, 10], [0, 10, 10]];
    let facets = [
        [0, 2, 1],
        [0, 3, 2],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
        [4, 5, 6],
        [4, 6, 7],
    ];
    let mut stl = String::from("solid cube\n");
    for f in &facets[..if open { 10 } else { 12 }] {
        let f = if inside_out { [f[0], f[2], f[1]] } else { *f };
        stl.push_str("facet normal 0 0 0\nouter loop\n");
        for i in f {
            stl.push_str(&format!("vertex {} {} {}\n", q[i][0], q[i][1], q[i][2]));
        }
        stl.push_str("endloop\nendfacet\n");
    }
    stl + "endsolid cube\n"
}

/// The imported cube and a box centred on the origin, which share the 5 mm
/// cube at the corner.
fn with_a_box_on_its_corner(stl: String, name: &str) -> (Mcp, String) {
    let mut mcp = session();
    let r = mcp.call("doc_import", json!({"content": stl, "name": name, "encoding": "text"}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call(
        "edit",
        json!({"ops": [
        {"op": "add", "feature": {"type": "box", "length": 10, "width": 10, "height": 10}}
    ], "build": true}),
    );
    assert!(!r.is_error, "{}", r.text);
    (mcp, r.text)
}

#[test]
fn an_inside_out_import_is_turned_outward_and_said_so() {
    let (mut mcp, built) = with_a_box_on_its_corner(cube_stl(true, false), "shell.stl");
    assert!(
        built.contains(
            "warning (f1): 1 solid was inside out, its faces pointed into the material, so it was turned outward"
        ),
        "{built}"
    );
    assert!(!built.contains("its faces point into the material"), "{built}");
    let r = mcp.call("interference", json!({}));
    assert!(
        r.text.contains("body1 \"shell\" / body2 \"Box\": 125 mm3 overlap, from (0, 0, 0) to (5, 5, 5)"),
        "{}",
        r.text
    );
    let r = mcp.call("inspect", json!({"body": "body1"}));
    assert!(r.text.contains("vol 1000 mm3") && !r.text.contains("inside out"), "{}", r.text);
}

/// A document saved before imports were turned keeps the inside out cube it
/// stored, so the build and the tools still have to say so and answer right.
#[test]
fn a_stored_inside_out_body_is_said_so_and_still_checked_right() {
    use base64::Engine as _;
    let brep =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/inside_out_cube.brep")).unwrap();
    let mut mcp = session();
    let r = mcp.call(
        "edit",
        json!({"ops": [
        {"op": "add", "feature": {"type": "import", "name": "shell", "format": "brep",
                                  "brep": base64::engine::general_purpose::STANDARD.encode(brep)}},
        {"op": "add", "feature": {"type": "box", "length": 10, "width": 10, "height": 10}}
    ], "build": true}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("warning (f1): shell is inside out, its faces point into the material"), "{}", r.text);
    let r = mcp.call("interference", json!({}));
    assert!(
        r.text.contains("body1 \"shell\" / body2 \"Box\": 125 mm3 overlap, from (0, 0, 0) to (5, 5, 5)"),
        "{}",
        r.text
    );
    assert!(!r.text.contains("NOT CHECKED"), "{}", r.text);
    let r = mcp.call("inspect", json!({"body": "body1"}));
    assert!(r.text.contains("vol 1000 mm3") && r.text.contains("! this body is inside out"), "{}", r.text);
}

#[test]
fn a_body_that_is_not_a_solid_is_never_called_clear() {
    let (mut mcp, built) = with_a_box_on_its_corner(cube_stl(false, true), "tray.stl");
    assert!(built.contains("body1 \"tray\": 10.0 x 10.0 x 10.0 mm, 5 faces"), "no volume is given: {built}");
    let r = mcp.call("interference", json!({}));
    assert!(!r.is_error, "{}", r.text);
    assert!(
        r.text.starts_with(
            "NOT CHECKED: 1 pair that may overlap, because one of the two bodies cannot be judged:\n  \
             body1 \"tray\" is a surface, not a solid, so it has no inside\n\
             No overlap among the pairs that were checked."
        ),
        "{}",
        r.text
    );
    assert!(!r.text.contains("No bodies overlap"), "{}", r.text);
    let r = mcp.call("section", json!({"axis": "Z", "at": 5, "bodies": ["body1"], "outline": false}));
    assert!(r.text.contains("NOT A SOUND SOLID: body1 is a surface, not a solid, so it has no inside."), "{}", r.text);
    // Swept: clear only where the box has moved out of the tray's reach.
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "param", "name": "slide", "expr": 0},
            {"op": "add", "feature": {"type": "move", "dx": "slide", "bodies": ["body2"]}}
        ]}),
    );
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("interference", json!({"sweep": {"param": "slide", "from": 0, "to": 40, "steps": 2}}));
    assert!(r.text.contains("slide = 0: no overlap found (body1 not judged, its pairs not checked)"), "{}", r.text);
    assert!(r.text.contains("slide = 40: clear"), "{}", r.text);
    assert!(
        r.text.contains(
            "At 1 step a body could not be judged and its pairs were NOT CHECKED: \
             body1 \"tray\" is a surface, not a solid, so it has no inside."
        ),
        "{}",
        r.text
    );
}

#[test]
fn interference_reports_overlaps_and_gaps_and_sweeps_a_parameter() {
    let mut mcp = session();
    let r = mcp.call("edit", json!({"ops": assembly()}));
    assert!(!r.is_error, "{}", r.text);

    let r = mcp.call("interference", json!({}));
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.starts_with("No bodies overlap."), "{}", r.text);
    assert!(r.text.contains("body1 \"Block\" / body2 \"Pin\": 0.5 mm apart"), "{}", r.text);

    // Checking changes nothing: no feature is added and no body is replaced.
    let before = mcp.call("doc_get", json!({})).text;
    let r = mcp.call(
        "interference",
        json!({"bodies": ["Block", "Pin"], "sweep": {"param": "drop", "from": 0, "to": 1.5, "steps": 4}}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.starts_with("Overlaps at 2 of 4 steps: drop = 1, 1.5 mm."), "{}", r.text);
    assert!(r.text.contains("drop = 0: clear, closest body1/body2 0.5 mm"), "{}", r.text);
    assert!(r.text.contains("drop = 0.5: clear, closest body1/body2 touching"), "{}", r.text);
    assert!(r.text.contains("drop = 1: CLASH body1/body2 14.137 mm3"), "{}", r.text);
    assert_eq!(mcp.call("doc_get", json!({})).text, before);

    let swept = json!({"param": "drop", "from": 0, "to": 1.5, "steps": 4, "refine": true});
    let r = mcp.call("interference", json!({"bodies": ["Block", "Pin"], "sweep": swept}));
    let first = r.text.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("First contact: body1 \"Block\" / body2 \"Pin\", still clear at drop = 0.5 mm"),
        "{first}"
    );
    assert!(r.text.contains("Overlaps at 2 of 4 steps"), "{}", r.text);

    // Halfway the pin fails, so nothing says the pair is clear there.
    let pin = |expr| json!({"ops": [{"op": "param", "name": "pinh", "expr": expr}, {"op": "update", "id": "cy1", "patch": {"height": "pinh"}}]});
    let r = mcp.call("edit", pin("if(drop == 1; 0; 10)"));
    assert!(!r.is_error, "{}", r.text);
    let swept = json!({"param": "drop", "from": 0, "to": 2, "steps": 2, "refine": true});
    let r = mcp.call("interference", json!({"bodies": ["Block", "Pin"], "sweep": swept}));
    let top: Vec<&str> = r.text.lines().take(2).collect();
    assert!(top[0].ends_with("still clear at drop = 0 mm, overlapping at 2 mm."), "{}", r.text);
    assert!(top[1].contains("drop = 1 mm could not be checked: Pin was not built"), "{}", r.text);

    // A body whose feature fails at one step is a note on that step, with the
    // reason it failed, and the rest of the sweep still counts.
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "param", "name": "pinh", "expr": 10},
            {"op": "update", "id": "cy1", "patch": {"height": "pinh"}}
        ]}),
    );
    assert!(!r.is_error, "{}", r.text);
    let r =
        mcp.call("interference", json!({"bodies": ["Block", "Pin"], "sweep": {"param": "pinh", "values": [10, 0]}}));
    assert!(!r.is_error, "{}", r.text);
    assert!(
        r.text
            .contains("pinh = 0: clear (Pin not built) (features failed: cy1: Cylinder: height must be greater than 0"),
        "{}",
        r.text
    );
    assert!(r.text.contains("1 step had failed features"), "{}", r.text);
    assert!(r.text.contains("Pin was not built at 1 step (pinh = 0 mm)"), "{}", r.text);
    let r =
        mcp.call("interference", json!({"bodies": ["Block", "Nope"], "sweep": {"param": "pinh", "values": [10, 0]}}));
    assert!(r.is_error && r.text.starts_with("no body 'Nope' at any step of the sweep"), "{}", r.text);

    let r = mcp.call("interference", json!({"bodies": ["Nope"]}));
    assert!(r.is_error && r.text.contains("no body 'Nope'"), "{}", r.text);
    let r = mcp.call("interference", json!({"sweep": {"param": "nope", "values": [1]}}));
    assert!(r.is_error && r.text.contains("no parameter 'nope' to sweep"), "{}", r.text);
}

/// Each triangle's corners in a binary STL, as the lowest and highest corner.
fn stl_box(path: &std::path::Path) -> ([f32; 3], [f32; 3]) {
    let d = std::fs::read(path).expect("the STL");
    let n = u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for t in 0..n {
        for c in 0..3 {
            for k in 0..3 {
                let o = 84 + t * 50 + 12 + c * 12 + k * 4;
                let v = f32::from_le_bytes(d[o..o + 4].try_into().unwrap());
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
    }
    (lo, hi)
}

#[test]
fn a_named_part_exports_to_a_file_of_its_name_lying_flat() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let mut mcp = session();
    // A plate tipped over at an angle, and a rod on its side.
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "add", "feature": {"type": "box", "length": 30, "width": 4, "height": 10, "name": "Plate"}},
            {"op": "add", "feature": {"type": "move", "rx": 30, "ry": 20, "rz": 10, "dz": 50, "bodies": ["body1"]}},
            {"op": "add", "feature": {"type": "cylinder", "radius": 5, "height": 40, "name": "Rod"}},
            {"op": "add", "feature": {"type": "move", "rx": 90, "dx": 40, "bodies": ["body2"]}},
            {"op": "add", "feature": {"type": "duplicate", "dx": 20, "bodies": ["body2"], "name": "Spare rod"}}
        ], "build": true}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("body3 \"Spare rod\""), "{}", r.text);

    let path = tmp.path().join("parts.stl");
    let r =
        mcp.call("export", json!({"path": path.to_string_lossy(), "format": "stl", "separate": true, "layFlat": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("Laid flat: body1 on F3, body2 on F"), "{}", r.text);
    let parts = tmp.path().join("parts");
    let (lo, hi) = stl_box(&parts.join("Plate.stl"));
    assert!(lo[2].abs() < 1e-3 && (hi[2] - 4.0).abs() < 1e-3, "the plate lies on a big face: {lo:?} {hi:?}");
    let (lo, hi) = stl_box(&parts.join("Rod.stl"));
    assert!(lo[2].abs() < 1e-3 && (hi[2] - 40.0).abs() < 1e-3, "the rod stands on an end: {lo:?} {hi:?}");
    assert!(parts.join("Spare rod.stl").is_file() || parts.join("Spare_rod.stl").is_file());

    // A folder path with no extension still gives files a slicer knows.
    let bare = tmp.path().join("bare");
    let r = mcp.call("export", json!({"path": bare.to_string_lossy(), "format": "stl", "separate": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(bare.join("Plate.stl").is_file(), "{}", r.text);
    // Nor does a dot in the folder's name.
    let dotted = tmp.path().join("bracket_v1.2");
    let r = mcp.call("export", json!({"path": dotted.to_string_lossy(), "format": "stl", "separate": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(dotted.join("Plate.stl").is_file(), "{}", r.text);

    // A part whose name is taken by a folder refuses before anything moves.
    std::fs::remove_file(parts.join("Rod.stl")).unwrap();
    std::fs::create_dir(parts.join("Rod.stl")).unwrap();
    let before = std::fs::read(parts.join("Plate.stl")).unwrap();
    let r = mcp.call("export", json!({"path": path.to_string_lossy(), "format": "stl", "separate": true}));
    assert!(r.is_error && r.text.contains("Rod.stl is a folder"), "{}", r.text);
    assert_eq!(std::fs::read(parts.join("Plate.stl")).unwrap(), before, "the old plate was replaced");

    // A face picked by index, on one body exported alone.
    let one = tmp.path().join("plate.stl");
    let r = mcp.call(
        "export",
        json!({"path": one.to_string_lossy(), "format": "stl", "body": "Plate", "layFlat": {"Plate": 0}}),
    );
    assert!(!r.is_error, "{}", r.text);
    let (lo, hi) = stl_box(&one);
    assert!(lo[2].abs() < 1e-3 && (hi[2] - 30.0).abs() < 1e-3, "on its 4 x 10 end: {lo:?} {hi:?}");

    // The STEP names its top assembly after the file and its parts after
    // the bodies, and no temporary name is left in it or beside it.
    let step = tmp.path().join("claw.step");
    let r = mcp.call("export", json!({"path": step.to_string_lossy(), "format": "step"}));
    assert!(!r.is_error, "{}", r.text);
    let text = std::fs::read_to_string(&step).expect("the STEP");
    assert!(text.contains("PRODUCT('claw'") && text.contains("PRODUCT('Plate'"), "no names in the STEP");
    assert!(!text.contains("partial"), "a temporary name reached the STEP");
    let left: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains(".partial-"))
        .collect();
    assert!(left.is_empty(), "temporary files left: {left:?}");
}

#[test]
fn a_section_gives_the_outline_and_the_numbers_a_beam_check_needs() {
    let mut mcp = session();
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "add", "feature": {"type": "box", "length": 20, "width": 10, "height": 30, "name": "Beam"}},
            {"op": "add", "feature": {"type": "cylinder", "radius": 5, "height": 40, "name": "Tube"}},
            {"op": "add", "feature": {"type": "cylinder", "radius": 3, "height": 50, "operation": "cut", "targets": ["body2"]}},
            {"op": "add", "feature": {"type": "move", "dx": 30, "bodies": ["body2"]}}
        ]}),
    );
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("section", json!({"axis": "Z", "at": 1}));
    assert!(!r.is_error, "{}", r.text);
    assert!(r.text.contains("body1 \"Beam\": area 200 mm2 in 1 piece\n"), "{}", r.text);
    assert!(r.text.contains("Ix = 1667 mm4 (bending about x), Iy = 6667 mm4, Ixy = 0 mm4"), "{}", r.text);
    assert!(r.text.contains("loop 1 (outline, 4 points): [[-10,-5],[10,-5],[10,5],[-10,5]]"), "{}", r.text);
    // A tube, against pi (R^2 - r^2) and pi/4 (R^4 - r^4) within a quarter percent.
    let r = mcp.call("section", json!({"axis": "Z", "at": 1, "bodies": ["Tube"], "outline": false}));
    let number = |after: &str| -> f64 {
        let at = r.text.find(after).unwrap_or_else(|| panic!("no {after} in {}", r.text)) + after.len();
        r.text[at..].split(' ').next().unwrap().parse().unwrap()
    };
    let pi = std::f64::consts::PI;
    assert!((number("area ") / (pi * 16.0) - 1.0).abs() < 2.5e-3, "{}", r.text);
    assert!((number("Ix = ") / (pi / 4.0 * 544.0) - 1.0).abs() < 2.5e-3, "{}", r.text);
    assert!(r.text.contains("in 1 piece with 1 hole"), "{}", r.text);
    assert!(!r.text.contains("Beam"), "{}", r.text);
    // At 45 degrees the beam's cut is root 2 longer.
    let r = mcp.call("section", json!({"origin": [0, 0, 0], "normal": [0, 1, 1], "bodies": ["Beam"]}));
    assert!(r.text.contains("area 282.8 mm2"), "{}", r.text);
    // A plane on the bottom face reads like one on the top face.
    for (at, side) in [(-15, "plus"), (15, "less")] {
        let r = mcp.call("section", json!({"axis": "Z", "at": at, "bodies": ["Beam"], "outline": false}));
        assert!(r.text.contains("body1 \"Beam\": area 200 mm2 in 1 piece\n"), "Z = {at}: {}", r.text);
        let note = format!("the plane lies on a face of it, so this is the section at Z = {at} {side} a hair");
        assert!(r.text.contains(&note), "Z = {at}: {}", r.text);
    }
    // Far from the origin, where single precision is coarser than a micron.
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "add", "feature": {"type": "move", "dx": 1000.3, "dz": 515.3, "bodies": ["body1"]}}
        ]}),
    );
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("section", json!({"axis": "Z", "at": 500.3, "bodies": ["Beam"], "outline": false}));
    assert!(r.text.contains("area 200 mm2 in 1 piece") && r.text.contains("Z = 500.3 plus a hair"), "{}", r.text);
    let r = mcp.call("section", json!({"axis": "Z", "at": 510, "bodies": ["Beam"], "outline": false}));
    assert!(r.text.contains(", Ixy = 0 mm4"), "{}", r.text);
    let r = mcp.call("section", json!({"axis": "X", "at": 500}));
    assert!(r.text.ends_with("The plane misses every body."), "{}", r.text);
}

#[test]
fn a_list_of_bodies_exports_only_those_merged_or_one_file_each() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let mut mcp = session();
    let r = mcp.call(
        "edit",
        json!({"ops": [
            {"op": "add", "feature": {"type": "box", "length": 10, "width": 10, "height": 10, "name": "Left"}},
            {"op": "add", "feature": {"type": "box", "length": 10, "width": 10, "height": 10, "name": "Middle"}},
            {"op": "add", "feature": {"type": "move", "dx": 30, "bodies": ["body2"]}},
            {"op": "add", "feature": {"type": "box", "length": 10, "width": 10, "height": 10, "name": "Right"}},
            {"op": "add", "feature": {"type": "move", "dx": 60, "bodies": ["body3"]}}
        ], "build": true}),
    );
    assert!(!r.is_error, "{}", r.text);

    let path = tmp.path().join("pick.stl");
    let r = mcp.call("export", json!({"path": path.to_string_lossy(), "format": "stl", "bodies": ["body1", "Right"]}));
    assert!(!r.is_error, "{}", r.text);
    let raw = std::fs::read(&path).unwrap();
    assert_eq!(u32::from_le_bytes(raw[80..84].try_into().unwrap()), 24, "two boxes of 12 triangles");
    let (lo, hi) = stl_box(&path);
    assert!((lo[0] + 5.0).abs() < 1e-3 && (hi[0] - 65.0).abs() < 1e-3, "{lo:?} {hi:?}");

    let parts = tmp.path().join("parts.stl");
    let r = mcp.call(
        "export",
        json!({"path": parts.to_string_lossy(), "format": "stl", "separate": true, "bodies": ["Middle", "body3"]}),
    );
    assert!(!r.is_error, "{}", r.text);
    let mut names: Vec<String> = std::fs::read_dir(tmp.path().join("parts"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Middle.stl", "Right.stl"]);

    let r = mcp.call("export", json!({"path": path.to_string_lossy(), "format": "stl", "bodies": ["body1", "nope"]}));
    assert!(r.is_error && r.text.contains("nope"), "{}", r.text);
}
