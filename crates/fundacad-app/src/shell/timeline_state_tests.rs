use serde_json::json;

use super::{
    field_text, menu, pick, related, seeds, shown, typed_edit, Act, Clicks, Entry, FieldKind, RowClick, Seeds,
};
use crate::selection::Pick;
use crate::timeline::fixture::{doc, strings};
use crate::timeline::rows::Rows;

fn on(act: Act, label: &str) -> Entry {
    Entry::Item { act: Some(act), label: label.into(), keys: "", danger: false }
}

fn rows(keys: &[&str]) -> Rows {
    Rows { keys: strings(keys), anchor: keys.first().map(|k| (*k).to_owned()) }
}

#[test]
fn one_plain_step_gets_the_full_menu_without_reset_or_remove() {
    let d = doc();
    assert_eq!(
        menu(&d, &strings(&["bore"])),
        vec![
            Entry::Item { act: Some(Act::Rename), label: "Rename".into(), keys: "F2", danger: false },
            on(Act::Suppress(true), "Suppress"),
            on(Act::RollBefore, "Roll back before this"),
            on(Act::RollHere, "Roll to here"),
            on(Act::Note, "Add note"),
            Entry::Separator,
            Entry::Item { act: Some(Act::Delete), label: "Delete".into(), keys: "Del", danger: true },
        ]
    );
}

#[test]
fn a_named_suppressed_step_with_a_note_offers_reset_unsuppress_and_remove() {
    let mut d = doc();
    d["suppressed"] = json!(["base", "lone"]);
    d.insert("featureNotes".into(), json!({"base": "check the fillet"}));
    let labels: Vec<String> = menu(&d, &strings(&["base"]))
        .into_iter()
        .map(|e| match e {
            Entry::Item { label, .. } => label,
            Entry::Separator => "-".into(),
        })
        .collect();
    assert_eq!(
        labels,
        strings(&[
            "Rename",
            "Reset name",
            "Unsuppress",
            "Roll back before this",
            "Roll to here",
            "Edit note",
            "Remove note",
            "-",
            "Delete"
        ])
    );
    assert!(menu(&d, &strings(&["base"])).contains(&on(Act::Suppress(false), "Unsuppress")));
}

#[test]
fn several_steps_get_the_shared_items_and_the_single_ones_off() {
    let d = doc();
    let off = |label: &str| Entry::Item { act: None, label: label.into(), keys: "", danger: false };
    let three = menu(&d, &strings(&["pad", "round", "lone"]));
    assert_eq!(
        three,
        vec![
            off("Rename (select one feature)"),
            on(Act::Suppress(true), "Suppress these 3"),
            off("Roll back before this (select one feature)"),
            Entry::Separator,
            Entry::Item { act: Some(Act::Delete), label: "Delete these 3".into(), keys: "Del", danger: true },
        ]
    );
    let mut all = doc();
    all["suppressed"] = json!(["lone", "round"]);
    assert_eq!(menu(&all, &strings(&["round", "lone"]))[1], on(Act::Suppress(false), "Unsuppress these 2"));
    assert!(menu(&d, &[]).is_empty());
}

#[test]
fn a_plain_click_on_the_open_row_folds_it_and_a_modified_one_does_not() {
    let order = strings(&["base", "pad", "hole", "bore"]);
    let open = rows(&["pad"]);
    assert_eq!(pick(&open, &order, "pad", false, false), Rows::default());
    assert_eq!(pick(&open, &order, "bore", false, false), rows(&["bore"]));
    assert_eq!(
        pick(&open, &order, "bore", true, false),
        Rows { keys: strings(&["pad", "bore"]), anchor: Some("bore".into()) }
    );
    assert_eq!(
        pick(&open, &order, "bore", false, true),
        Rows { keys: strings(&["pad", "hole", "bore"]), anchor: Some("pad".into()) }
    );
    let two = Rows { keys: strings(&["pad", "bore"]), anchor: Some("pad".into()) };
    assert_eq!(pick(&two, &order, "pad", false, false), rows(&["pad"]), "a click in a run takes that row alone");
}

#[test]
fn the_filter_shows_what_the_viewport_pick_relates_to_while_on() {
    let d = doc();
    let every = strings(&["base", "pad", "hole", "bore", "round", "lid", "lone"]);
    assert_eq!(shown(&d, &[], false), every, "nothing picked in the viewport filters nothing");
    assert_eq!(shown(&d, &strings(&["round"]), false), strings(&["pad", "round"]));
    assert_eq!(shown(&d, &strings(&["round"]), true), every);
    assert_eq!(shown(&d, &strings(&["gone"]), false), every, "a seed the document lost filters nothing");
    assert_eq!(related(&d, &[]), None);
    assert_eq!(related(&d, &strings(&["lid", "hole"])), Some(strings(&["hole", "bore", "lid"])));
}

#[test]
fn a_field_left_as_it_was_writes_nothing() {
    let mut d = doc();
    d.insert("featureNotes".into(), json!({"pad": "7 deep"}));
    assert_eq!(field_text(&d, FieldKind::Rename, "bore"), "Extrude", "the row's own unnumbered name");
    assert_eq!(field_text(&d, FieldKind::Rename, "base"), "Outline");
    assert_eq!(typed_edit(&d, FieldKind::Rename, "bore", "Extrude"), None);
    assert_eq!(typed_edit(&d, FieldKind::Rename, "bore", "  Extrude "), None);
    assert_eq!(typed_edit(&d, FieldKind::Rename, "bore", "Extrude 2"), Some("Extrude 2".into()));
    assert_eq!(typed_edit(&d, FieldKind::Rename, "base", "Outline"), None);
    assert_eq!(typed_edit(&d, FieldKind::Rename, "bore", "Bore"), Some("Bore".into()));
    assert_eq!(typed_edit(&d, FieldKind::Rename, "base", ""), Some(String::new()), "blank resets the name");
    assert_eq!(typed_edit(&d, FieldKind::Note, "pad", "7 deep"), None);
    assert_eq!(typed_edit(&d, FieldKind::Note, "pad", " 9 deep "), Some("9 deep".into()));
    assert_eq!(typed_edit(&d, FieldKind::Note, "hole", ""), None);
    assert_eq!(typed_edit(&d, FieldKind::Note, "hole", "XZ"), Some("XZ".into()));
}

#[test]
fn a_node_body_step_offers_edit_only_while_its_package_runs() {
    let d = json!({"features": [{"id": "nb", "type": "organic", "nodes": [], "chains": []}]});
    let m = menu(d.as_object().unwrap(), &strings(&["nb"]));
    assert!(!m.contains(&on(Act::Edit, "Edit")));
    assert!(!menu(&doc(), &strings(&["bore"])).contains(&on(Act::Edit, "Edit")));
}

/// One click as gpui delivers it: the press reaches the card's capture first and stops there when it opens a row,
/// else the release over `row` clicks it. Returns the row opened, or what the release did.
fn click(c: &mut Clicks, count: usize, row: Option<&str>, editing: Option<&str>) -> Result<String, Option<RowClick>> {
    if let Some(open) = c.down(count) {
        return Ok(open);
    }
    Err(row.map(|id| c.up(count, false, id, editing)))
}

#[test]
fn a_double_click_opens_the_row_its_first_click_landed_on_though_the_list_moved() {
    for editing in [None, Some("fillet1"), Some("sketch1")] {
        let mut c = Clicks::default();
        assert_eq!(click(&mut c, 1, Some("fillet2"), editing), Err(Some(RowClick::Pick)));
        // The edited row's values folded, so the second press lands on the row below, or in the values just opened.
        for under in [Some("extrude3"), None] {
            let mut c2 = Clicks::default();
            click(&mut c2, 1, Some("fillet2"), editing).unwrap_err();
            assert_eq!(click(&mut c2, 2, under, editing), Ok("fillet2".into()), "{editing:?} {under:?}");
        }
        assert_eq!(click(&mut c, 2, Some("fillet2"), editing), Ok("fillet2".into()));
    }
}

#[test]
fn a_double_click_on_the_row_being_edited_keeps_the_edit() {
    let mut c = Clicks::default();
    assert_eq!(click(&mut c, 1, Some("fillet2"), Some("fillet2")), Err(Some(RowClick::CloseLater)));
    assert_eq!(c.closing.as_deref(), Some("fillet2"));
    assert_eq!(click(&mut c, 2, Some("fillet2"), Some("fillet2")), Ok("fillet2".into()));
    assert_eq!(c.closing, None, "the second click cancels the close");
}

#[test]
fn a_single_click_on_the_row_being_edited_closes_it_once_no_other_click_follows() {
    let mut c = Clicks::default();
    assert_eq!(click(&mut c, 1, Some("fillet2"), Some("fillet2")), Err(Some(RowClick::CloseLater)));
    assert_eq!(c.closing.as_deref(), Some("fillet2"));
    assert_eq!(click(&mut c, 1, None, Some("fillet2")), Err(None));
    assert_eq!(c.closing, None, "a press elsewhere on the card cancels the close");
    assert_eq!(c.up(1, true, "fillet2", Some("fillet2")), RowClick::Pick, "a ctrl or shift click only picks");
    assert_eq!(c.up(1, false, "fillet1", Some("fillet2")), RowClick::Pick);
}

#[test]
fn clicks_in_a_rows_values_go_to_the_control_only() {
    let mut c = Clicks::default();
    click(&mut c, 1, Some("fillet2"), None).unwrap_err();
    // A single and then a double click on the Radius field: no row hears either, so nothing folds or is picked.
    assert_eq!(click(&mut c, 1, None, None), Err(None));
    assert_eq!(click(&mut c, 2, None, None), Err(None));
    assert_eq!(click(&mut c, 3, None, None), Err(None));
    // Had the list moved a row under the field's second press, the row ignores it too.
    let mut c = Clicks::default();
    click(&mut c, 1, None, None).unwrap_err();
    assert_eq!(click(&mut c, 2, Some("extrude3"), None), Err(Some(RowClick::Ignore)));
}

#[test]
fn a_triple_click_opens_the_row_once() {
    let mut c = Clicks::default();
    click(&mut c, 1, Some("fillet2"), None).unwrap_err();
    assert!(click(&mut c, 2, Some("fillet2"), None).is_ok());
    assert_eq!(click(&mut c, 3, Some("fillet2"), Some("fillet2")), Err(Some(RowClick::Ignore)));
}

#[test]
fn a_plain_click_on_the_open_row_folds_it() {
    let order = strings(&["a", "b", "c"]);
    assert_eq!(pick(&rows(&["b"]), &order, "b", false, false), Rows::default());
    assert_eq!(pick(&rows(&["a"]), &order, "b", false, false), rows(&["b"]));
}

fn face(body: &str, face: u32) -> Pick {
    Pick::Face { body: body.into(), face, point: [0.; 3], normal: [0., 0., 1.] }
}

/// body1's faces 0 and 1 the pad made, face 2 the bore, face 3 the round.
fn owner(body: &str, face: u32) -> Option<String> {
    let made = ["pad", "pad", "bore", "round"];
    (body == "body1").then(|| made.get(face as usize).map(|s| (*s).to_owned())).flatten()
}

#[test]
fn a_picked_face_lights_the_step_that_made_it() {
    let d = doc();
    let got = seeds(&d, &[face("body1", 2), face("body1", 3)], &[], owner, |_, _| Vec::new());
    assert_eq!(got, Seeds { own: Vec::new(), near: strings(&["bore", "round"]) });
    assert_eq!(seeds(&d, &[face("gone", 0)], &[], owner, |_, _| Vec::new()), Seeds::default());
}

#[test]
fn a_picked_edge_lights_the_steps_of_the_faces_it_parts() {
    let d = doc();
    let edge = Pick::Edge { body: "body1".into(), edge: 7, mid: [0.; 3], dir: None };
    let got = seeds(&d, &[edge.clone()], &[], owner, |b, e| if b == "body1" && e == 7 { vec![1, 2] } else { vec![] });
    assert_eq!(got.near, strings(&["pad", "bore"]));
    assert!(seeds(&d, &[edge], &[], owner, |_, _| Vec::new()).all().is_empty());
}

#[test]
fn a_picked_body_selects_its_maker_and_lights_the_steps_it_went_through() {
    let d = doc();
    let got = seeds(&d, &[Pick::Body { body: "body1".into() }], &[], owner, |_, _| Vec::new());
    assert_eq!(got, Seeds { own: strings(&["pad"]), near: strings(&["bore"]) });
    assert_eq!(got.all(), strings(&["pad", "bore"]));
}

#[test]
fn a_sketch_or_an_items_row_of_a_step_selects_that_step() {
    let d = doc();
    let got =
        seeds(&d, &[Pick::Sketch { feature: "hole".into() }, Pick::Plane { id: "XY".into() }], &[], owner, |_, _| {
            Vec::new()
        });
    assert_eq!(got.own, strings(&["hole"]));
    let items = strings(&["s:base", "b:body2", "l:sun", "o:XY", "f:Bodies"]);
    let got = seeds(&d, &[face("body1", 0)], &items, owner, |_, _| Vec::new());
    assert_eq!(got, Seeds { own: strings(&["base", "lid"]), near: strings(&["pad"]) });
}
