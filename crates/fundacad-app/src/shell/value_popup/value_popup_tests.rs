use serde_json::json;

use super::tools::{chip_face, chip_icon, chip_press, chip_tip, spec, step_value, ChipSpec, Label};
use super::{value_w, walk, VALUE_MAX, VALUE_MIN};

#[test]
fn tab_walks_the_fields_round_and_shift_tab_back() {
    assert_eq!(walk(3, None, false), Some(0));
    assert_eq!(walk(3, Some(0), false), Some(1));
    assert_eq!(walk(3, Some(2), false), Some(0));
    assert_eq!(walk(3, Some(0), true), Some(2));
    assert_eq!(walk(0, None, false), None);
}

#[test]
fn a_value_is_as_wide_as_its_text_between_a_floor_and_a_cap() {
    let mut app = gpui::TestAppContext::single();
    app.add_empty_window().update(|window, _| {
        assert_eq!(value_w("", 13., window), VALUE_MIN);
        assert!(value_w("123456", 13., window) > value_w("123", 13., window));
        assert!(value_w("123", 15., window) > value_w("123", 13., window));
        assert_eq!(value_w(&"8".repeat(400), 13., window), VALUE_MAX);
    });
}

#[test]
fn each_tool_shows_fc1s_fields() {
    let names = |ty| spec(ty).map(|(f, _)| f.iter().map(|f| f.field).collect::<Vec<_>>());
    assert_eq!(names("press-pull"), Some(vec!["distance", "taper"]));
    assert_eq!(names("shell"), Some(vec!["thickness"]));
    assert_eq!(names("patternLinear"), Some(vec!["spacing", "count"]));
    assert_eq!(names("patternCircular"), Some(vec!["angle", "count"]));
    assert_eq!(names("patternPath"), Some(vec!["spacing", "count"]));
    assert_eq!(names("pipe"), Some(vec!["diameter"]));
    assert_eq!(names("mirror"), None);
    let (shell, _) = spec("shell").unwrap();
    assert_eq!(shell[0].label, Label::Key("field.thickness"));
}

#[test]
fn push_pulls_switch_walks_fc1s_modes_and_is_lit_off_auto() {
    let f = json!({"type": "press-pull"});
    assert_eq!(chip_face(ChipSpec::Mode, &f).1, false);
    assert_eq!(chip_press(ChipSpec::Mode, &f), Some(("mode", json!("join"))));
    let f = json!({"type": "press-pull", "mode": "intersect"});
    assert_eq!(chip_press(ChipSpec::Mode, &f), Some(("mode", json!("auto"))));
    assert!(chip_face(ChipSpec::Mode, &json!({"mode": "cut"})).1);
}

#[test]
fn symmetric_flips() {
    let f = json!({"type": "extrude", "symmetric": true});
    assert!(chip_face(ChipSpec::Symmetric, &f).1);
    assert_eq!(chip_press(ChipSpec::Symmetric, &f), Some(("symmetric", json!(false))));
}

#[test]
fn a_pipes_switch_is_lit_while_it_has_a_wall() {
    let solid = json!({"type": "pipe", "diameter": 8});
    assert_eq!(chip_press(ChipSpec::Hollow, &solid), Some(("hollow", json!(true))));
    let tube = json!({"type": "pipe", "diameter": 8, "thickness": 1.5});
    assert!(chip_face(ChipSpec::Hollow, &tube).1 && !chip_face(ChipSpec::Hollow, &solid).1);
    assert_eq!(chip_press(ChipSpec::Hollow, &tube), Some(("hollow", json!(false))));
}

#[test]
fn alt_o_walks_new_join_cut_on_an_extrude_and_nothing_else() {
    use super::tools::next_operation;
    let ex = |op: &str| json!({"type": "extrude", "operation": op, "distance": -7.5, "regions": [[13.0, 5.0, 2.0]]});
    let walked: Vec<_> = ["new", "join", "cut", "intersect"].iter().map(|op| next_operation(&ex(op))).collect();
    assert_eq!(walked, [Some("join"), Some("cut"), Some("new"), Some("new")]);
    assert_eq!(next_operation(&json!({"type": "extrude", "distance": 3.25})), Some("join"));
    assert_eq!(next_operation(&json!({"type": "revolve", "operation": "join"})), None);
    assert_eq!(next_operation(&json!({"type": "press-pull", "mode": "cut"})), None);
}

#[test]
fn a_pinned_extrude_names_its_operation_and_alt_o() {
    use super::tools::value_prompt;
    let cut = json!({"type": "extrude", "operation": "cut", "distance": 4.5, "symmetric": true});
    let pinned = value_prompt(&cut, true).unwrap();
    assert!(pinned.starts_with("Cut · Alt+O operation"), "{pinned}");
    assert!(pinned.contains("Alt+S both ways") && !pinned.contains("negative cuts"), "{pinned}");
    let guessed = value_prompt(&cut, false).unwrap();
    assert!(guessed.contains("negative cuts") && !guessed.contains("Alt+O"), "{guessed}");
    let other = json!({"type": "shell", "faces": ["f1"]});
    assert_eq!(value_prompt(&other, true), value_prompt(&other, false));
}

#[test]
fn the_prompts_are_fc1s_lines() {
    use super::tools::{pick_prompt, value_prompt};
    use crate::selection::PickKind;
    use crate::tools::Target;
    let regions = Target { field: "regions", kind: PickKind::Area, many: true };
    let ex = json!({"type": "extrude", "regions": []});
    assert_eq!(pick_prompt(&ex, &regions).unwrap(), "Click a profile · Ctrl-click adds areas · Enter");
    let lin = json!({"type": "patternLinear", "count": 4, "spacing": 40, "axis": "X"});
    assert_eq!(
        value_prompt(&lin, false).unwrap(),
        "4 copies, 40 mm apart along X · drag an arrow · [ and ] change the count · Enter or click to apply · Esc"
    );
    let draft = json!({"type": "draft", "faces": [{}], "axis": "Y"});
    assert_eq!(
        value_prompt(&draft, false).unwrap(),
        "Drag or type an angle (max 60°) · pull along Y, X cycles · click to commit · Esc"
    );
    let shell = json!({"type": "shell", "faces": [{}]});
    assert_eq!(value_prompt(&shell, false).unwrap(), "Drag or type a thickness · click to commit · Esc");
    let shells = json!({"type": "shell", "faces": [{}, {}]});
    assert_eq!(value_prompt(&shells, false).unwrap(), "2 faces, drag or type a thickness · click to commit · Esc");
    let circ = json!({"type": "patternCircular", "count": 4, "angle": 360, "axis": "Z"});
    assert!(value_prompt(&circ, false).unwrap().starts_with("4 copies over 360° about Z, origin · click an edge"));
    let along = json!({"type": "patternPath", "count": 5, "path": "s1"});
    assert!(value_prompt(&along, false).unwrap().starts_with("5 copies, evenly along the path · "));
    let along = json!({"type": "patternPath", "count": 5, "path": "s1", "spacing": 12.5});
    assert!(value_prompt(&along, false).unwrap().starts_with("5 copies, 12.5 mm apart along the path · "));
}

#[test]
fn total_says_what_it_does_on_hover_as_fc1s_toggle_title() {
    assert_eq!(
        chip_tip(ChipSpec::Total, &json!({"type": "offsetFace"})).as_deref(),
        Some("Read and type the whole thickness to the opposite face instead of the change")
    );
    assert_eq!(
        chip_tip(ChipSpec::Symmetric, &json!({"type": "extrude"})).as_deref(),
        Some("Sweep both ways off the sketch plane, this depth each way (Alt+S)")
    );
    assert_eq!(chip_tip(ChipSpec::Style, &json!({"type": "textOnFace"})).as_deref(), Some("Style"));
    let cut = json!({"type": "press-pull", "mode": "cut"});
    assert_eq!(chip_tip(ChipSpec::Mode, &cut).as_deref(), Some("Takes the shape out of the bodies it overlaps"));
    assert_eq!(chip_icon(ChipSpec::Symmetric), Some("symmetric"));
    let popup = super::ValuePopup::new("p").chip("A", false, |_, _| {}).chip("B", true, |_, _| {}).tip("why");
    assert_eq!(popup.chips[0].tip, None);
    assert_eq!(popup.chips[1].tip.as_ref().map(|t| t.as_ref()), Some("why"));
}

#[test]
fn up_and_down_step_on_the_steps_lattice_as_dim_inputs_step_value() {
    assert_eq!(step_value(10.0, 0.5, 1), 10.5);
    assert_eq!(step_value(10.2, 0.5, 1), 10.5, "between steps lands on the next");
    assert_eq!(step_value(10.2, 0.5, -1), 10.0);
    assert_eq!(step_value(10.0, 0.5, -10), 5.0);
    assert_eq!(step_value(0.0, 1.0, -1), -1.0);
    assert_eq!(step_value(2.9, 0.1, 1), 3.0);
}

#[test]
fn an_extrude_or_press_pull_that_carries_on_says_what_the_next_pick_does() {
    use super::tools::{carry_prompt, value_prompt};
    let tail = crate::i18n::t("carry.promptProfile");
    let extrude = json!({"type": "extrude", "operation": "join", "distance": -7.25});
    let push = json!({"type": "press-pull", "distance": 3.5, "face": "f2"});
    let shell = json!({"type": "shell", "faces": ["f1", "f4"]});
    let has = |line: Option<String>| line.is_some_and(|l| l.contains(&tail));
    let got = [
        has(carry_prompt(&extrude, false, true)),
        has(carry_prompt(&extrude, true, true)),
        has(carry_prompt(&push, false, true)),
        has(carry_prompt(&extrude, false, false)),
        has(carry_prompt(&push, false, false)),
        has(carry_prompt(&shell, false, true)),
    ];
    assert_eq!(got, [true, true, true, false, false, false]);
    assert_eq!(value_prompt(&push, false), carry_prompt(&push, false, false));
}

#[test]
fn the_extrude_and_press_pull_lines_name_the_drag_the_steps_and_what_a_minus_does() {
    use super::tools::{round_prompt, value_prompt};
    let face = json!({"kind": "face", "by": "nearest", "point": [12.5, -3.25, 7.75]});
    let other = json!({"kind": "face", "by": "nearest", "point": [-4.5, 9.0, 2.25]});
    let lines = [
        value_prompt(&json!({"type": "extrude", "operation": "join", "distance": -6.5}), false).unwrap(),
        value_prompt(&json!({"type": "press-pull", "distance": 3.5}), false).unwrap(),
        value_prompt(&json!({"type": "press-pull", "distance": -2.75, "face": face}), false).unwrap(),
        value_prompt(&json!({"type": "press-pull", "distance": 4.0, "face": face, "direction": "axis"}), false)
            .unwrap(),
        value_prompt(&json!({"type": "press-pull", "distance": 1.5, "face": [face, other]}), false).unwrap(),
        round_prompt(true),
        round_prompt(false),
    ];
    let facts: Vec<_> = lines
        .iter()
        .map(|l| {
            let l = l.to_lowercase();
            [
                l.starts_with("drag or type") || l.contains(" · drag or type"),
                l.contains("negative cuts"),
                l.contains("up or down steps"),
                l.contains("t stops at a face"),
                l.contains("side handle tapers"),
                l.contains("diameter"),
                l.starts_with("2 faces"),
            ]
        })
        .collect();
    assert_eq!(
        facts,
        [
            [true, true, true, false, true, false, false],
            [true, true, true, false, false, false, false],
            [true, true, true, true, false, false, false],
            [true, true, true, false, false, false, false],
            [true, false, true, true, false, false, true],
            [true, false, true, false, false, true, false],
            [true, true, true, false, false, false, false],
        ]
    );
}

#[test]
fn a_field_is_plain_held_text_unless_its_owner_says_otherwise() {
    let plain = super::Field::new("Width", "mm");
    assert_eq!((plain.keyed, plain.active, plain.held), (false, false, true));
    let typed = super::Field::new("X", "in").keyed(true).active(true).held(false);
    assert_eq!((typed.keyed, typed.active, typed.held), (true, true, false));
    let back = typed.active(false).held(true);
    assert_eq!((back.keyed, back.active, back.held), (true, false, true));
}

#[test]
fn thicken_types_its_thickness_and_flips_symmetric() {
    use super::tools::value_prompt;
    let (fields, chip) = spec("thicken").unwrap();
    assert_eq!(fields.iter().map(|f| f.field).collect::<Vec<_>>(), ["thickness"]);
    assert_eq!(chip, Some(ChipSpec::Symmetric));
    let f = json!({"type": "thicken", "faces": [{}, {}], "thickness": 1, "symmetric": true});
    assert_eq!(chip_press(ChipSpec::Symmetric, &f), Some(("symmetric", json!(false))));
    let line = value_prompt(&f, false).unwrap();
    assert!(line.starts_with("2 faces, drag or type a thickness") && line.contains("symmetric (on)"), "{line}");
}

#[test]
fn text_on_face_types_its_depth_and_switches_to_engrave() {
    use super::tools::value_prompt;
    let (fields, chip) = spec("textOnFace").unwrap();
    assert_eq!(fields.iter().map(|f| f.field).collect::<Vec<_>>(), ["text", "height", "depth", "angle"]);
    assert_eq!(fields[0].label, super::tools::Label::Key("tool.text"));
    assert_eq!(chip, Some(ChipSpec::Engrave));
    let f = json!({"type": "textOnFace", "text": " Hi ", "depth": 1, "operation": "join"});
    assert_eq!(chip_face(ChipSpec::Engrave, &f), ("Engrave".into(), false));
    assert_eq!(chip_press(ChipSpec::Engrave, &f), Some(("operation", json!("cut"))));
    assert_eq!(value_prompt(&f, false).unwrap(), "Emboss \"Hi\" · type the text · Enter to commit · Esc");
    let cut = json!({"type": "textOnFace", "text": "Hi", "operation": "cut"});
    assert_eq!(chip_press(ChipSpec::Engrave, &cut), Some(("operation", json!("join"))));
    assert!(value_prompt(&cut, false).unwrap().starts_with("Engrave"));
}

#[test]
fn emboss_popup_edits_the_profile_without_letter_or_style_controls() {
    let (fields, chip) = spec("emboss").unwrap();
    assert_eq!(fields.iter().map(|f| f.field).collect::<Vec<_>>(), ["depth", "scale", "angle"]);
    assert_eq!(chip, Some(ChipSpec::Engrave));
    assert_eq!(super::tools::more_chips("emboss"), &[ChipSpec::Flip]);
    let f = json!({"type": "emboss", "depth": 2, "operation": "cut", "flip": true});
    assert_eq!(chip_press(ChipSpec::Engrave, &f), Some(("operation", json!("join"))));
    assert_eq!(chip_press(ChipSpec::Flip, &f), Some(("flip", json!(false))));
    assert_eq!(chip_tip(ChipSpec::Flip, &f).as_deref(), Some("Mirror the sketch before rotating it"));
}

#[test]
fn every_switch_of_a_value_box_explains_itself() {
    let plain = [ChipSpec::Profile, ChipSpec::Continuity];
    let types = ["extrude", "press-pull", "thicken", "rib", "thread", "emboss", "textOnFace", "fillet", "move"];
    for ty in types.into_iter().chain(["duplicate", "split", "offsetFace"]) {
        let f = json!({ "type": ty });
        let first = spec(ty).and_then(|(_, chip)| chip);
        for chip in first.into_iter().chain(super::tools::more_chips(ty).iter().copied()) {
            assert!(plain.contains(&chip) || chip_tip(chip, &f).is_some(), "{ty} {chip:?}");
        }
    }
}
