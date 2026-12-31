use std::collections::HashSet;

use super::{adjacent, assign, layout, GROUPS};
use crate::timeline::{
    fixture::{doc, strings},
    labels, ops,
};

#[test]
fn grouping_does_not_change_the_build_or_its_order_and_deletion_cleans_up() {
    let mut d = doc();
    let before = d.clone();
    let ids = strings(&["round", "bore"]);
    assert!(!adjacent(&d, &[]) && !adjacent(&d, &strings(&["pad", "bore"])));
    assert!(assign(&mut d, &strings(&["pad", "gone"]), "Absent").is_err());
    assert_eq!(d, before);
    assign(&mut d, &ids, "  Flange  ").unwrap();
    assert_eq!(d[GROUPS], serde_json::json!({"bore":"Flange","round":"Flange"}));
    assert_eq!(labels::step_label(&before, &d), "Edit history groups");
    assign(&mut d, &ids, " ").unwrap();
    assert_eq!(d, before);
    assign(&mut d, &ids, "Bore").unwrap();
    ops::delete(&mut d, &strings(&["round"])).unwrap();
    assert_eq!(d[GROUPS], serde_json::json!({"bore":"Bore"}));
    ops::delete(&mut d, &strings(&["bore"])).unwrap();
    assert!(!d.contains_key(GROUPS));
}

#[test]
fn search_combines_local_names_step_kinds_notes_and_groups_without_losing_the_filter() {
    let mut d = doc();
    let members = strings(&["base", "pad"]);
    ops::set_note(&mut d, "base", "Seat Ø16").unwrap();
    assign(&mut d, &members, "Flange").unwrap();
    let folded = HashSet::from(["base".to_owned()]);
    let rows = layout(&d, None, "", &folded, false);
    assert!(rows.headers[&0].collapsed);
    assert_eq!(rows.headers[&0].members, members);
    assert!(!rows.shown.contains("base") && !rows.shown.contains("pad"));
    let found = layout(&d, None, "  ø16    OUTline skETch  ", &folded, false);
    assert_eq!(found.shown, HashSet::from(["base".to_owned()]));
    assert!(!found.headers[&0].collapsed);
    let whole = layout(&d, None, "flAnGe", &folded, false);
    assert_eq!(whole.shown, members.into_iter().collect());
    let related = strings(&["pad", "round"]);
    let partial = layout(&d, Some(&related), "flange", &folded, false);
    assert_eq!(partial.shown, HashSet::from(["pad".to_owned()]));
    assert!(partial.headers[&1].filtered);
    assert!(layout(&d, Some(&related), "ø16", &folded, false).headers.is_empty());
    assert!(layout(&d, None, "", &folded, false).headers[&0].collapsed);
}

#[test]
fn the_rollback_marker_and_group_picker_keep_their_members_visible() {
    let mut d = doc();
    assign(&mut d, &strings(&["bore", "round", "lid"]), "Edges").unwrap();
    let folded = HashSet::from(["bore".to_owned()]);
    assert!(layout(&d, None, "", &folded, false).headers[&3].collapsed);
    assert!(!layout(&d, None, "", &folded, true).headers[&3].collapsed);
    ops::set_rollback(&mut d, 4);
    let rows = layout(&d, None, "", &folded, false);
    assert!(!rows.headers[&3].collapsed);
    assert!(rows.shown.contains("bore") && rows.shown.contains("round"));
    ops::set_rollback(&mut d, 3);
    assert!(layout(&d, None, "", &folded, false).headers[&3].collapsed);
}
