use gpui::{point, px, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{into_sight, label, named, offset, TILE_GAP, TILE_H};
use crate::shell::render_dock::materials::mat_library;
use crate::shell::test_app;
use crate::ui::compact;
use crate::viewport::material;
use crate::viewport::material_groups as groups;
use crate::viewport::Viewport;

fn own(id: &str, group: Option<&str>) -> Value {
    let mut m = json!({"id": id, "name": id, "color": "#336699"});
    if let Some(g) = group {
        m["group"] = json!(g);
    }
    m
}

#[test]
fn a_typed_name_finds_the_group_shown_under_it() {
    let lib = [own("a", Some("Lamp")), own("b", None)];
    assert_eq!(named("  ", &lib), None);
    assert_eq!(named(&label(None), &lib), Some(None));
    assert_eq!(named(" lamp ", &lib), Some(Some("Lamp".into())));
    assert_eq!(named(&label(Some("wood")).to_uppercase(), &lib), Some(Some("wood".into())));
    assert_eq!(named("My  shop", &lib), Some(Some("My shop".into())));
}

#[test]
fn a_section_starts_under_the_rows_of_the_ones_over_it() {
    let row = TILE_H + TILE_GAP;
    let head = offset(&[0, 0], 1, None);
    assert_eq!(offset(&[3, 0, 5], 2, None), 2. * head + 2. * row);
    assert_eq!(offset(&[3, 0, 5], 2, Some(4)), 3. * head + 4. * row);
}

type Rig<'a> = (Entity<Viewport>, &'a mut VisualTestContext);

fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let (_files, vp, cx) = test_app::open(app, None)?;
    cx.simulate_resize(gpui::size(px(1440.), px(2600.)));
    let mut doc = crate::files::new_document();
    let lib = [own("a", Some("Lamp")), own("b", Some("Lamp")), own("c", None), own("d", Some("wood"))];
    doc.insert("materials".into(), json!(lib));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    Some((vp, cx))
}

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn drag(from: &'static str, to: &'static str, cx: &mut VisualTestContext) {
    let at = |n: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(n).unwrap_or_else(|| panic!("{n}")).center();
    let (a, b) = (at(from, cx), at(to, cx));
    cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(a + point(px(8.), px(0.)), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(b, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn of(vp: &Entity<Viewport>, group: Option<&str>, cx: &VisualTestContext) -> Vec<String> {
    cx.read(|cx| groups::members(&material::library(vp.read(cx).doc()), group))
}

#[gpui::test]
fn a_header_folds_its_tiles_and_takes_the_material_dropped_on_it(app: &mut TestAppContext) {
    let Some((vp, cx)) = rig(app) else { return };
    assert!(!compact::on());
    assert!(cx.debug_bounds("rd-mat-a").is_some());
    assert!(cx.debug_bounds("rd-mat-d").is_none(), "a shipped group starts folded");
    click("rd-group-wood", cx);
    assert!(cx.debug_bounds("rd-mat-d").is_some());
    click("rd-group-Lamp", cx);
    assert!(cx.debug_bounds("rd-mat-a").is_none());

    drag("rd-mat-d", "rd-group-Lamp", cx);
    assert_eq!(of(&vp, Some("Lamp"), cx), ["a", "b", "d"]);
    drag("rd-mat-c", "rd-group-Lamp", cx);
    assert_eq!(of(&vp, None, cx), Vec::<String>::new());
    run("undo", cx);
    assert_eq!(of(&vp, None, cx), ["c"], "each drop is a step");
}

#[gpui::test]
fn a_dragged_pick_takes_all_picked_along(app: &mut TestAppContext) {
    let Some((vp, cx)) = rig(app) else { return };
    let keys = vec!["a".to_string(), "b".to_string()];
    cx.update(|_, cx| mat_library::set_picks(super::Rows { anchor: None, keys }, cx));
    cx.run_until_parked();
    drag("rd-mat-a", "rd-ungrouped", cx);
    assert_eq!(of(&vp, None, cx), ["a", "b", "c"]);
}

#[gpui::test]
fn a_new_group_and_its_name_are_one_step(app: &mut TestAppContext) {
    let Some((vp, cx)) = rig(app) else { return };
    cx.update(|window, cx| super::make(&vp, vec!["a".into(), "d".into()], window, cx));
    cx.run_until_parked();
    let input = cx.read(super::input).expect("the name is asked for");
    let first = cx.read(|cx| input.read(cx).value().to_string());
    assert_eq!(of(&vp, Some(&first), cx), ["a", "d"]);
    cx.update(|window, cx| input.update(cx, |i, cx| i.set_value("Handles", window, cx)));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(super::input).is_none());
    assert_eq!(of(&vp, Some("Handles"), cx), ["a", "d"]);
    run("undo", cx);
    assert_eq!((of(&vp, Some("Handles"), cx).len(), of(&vp, Some("Lamp"), cx)), (0, vec!["a".into(), "b".into()]));
}

#[gpui::test]
fn escape_keeps_the_name_a_group_had(app: &mut TestAppContext) {
    let Some((vp, cx)) = rig(app) else { return };
    cx.update(|window, cx| super::rename(&vp, "Lamp", window, cx));
    cx.run_until_parked();
    let input = cx.read(super::input).unwrap();
    cx.update(|window, cx| input.update(cx, |i, cx| i.set_value("Other", window, cx)));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(super::input).is_none());
    assert_eq!(of(&vp, Some("Lamp"), cx), ["a", "b"]);
}

#[gpui::test]
async fn a_material_file_dropped_adds_its_materials(app: &mut TestAppContext) {
    let Some((vp, cx)) = rig(app) else { return };
    let path = std::env::temp_dir().join(format!("fc-shop-{}.fmat", std::process::id()));
    std::fs::write(&path, material::serialize_library(&[own("z", Some("Shop"))])).unwrap();
    cx.executor().allow_parking();
    cx.update(|_, cx| mat_library::import_file(&vp, path.clone(), cx)).await;
    let _ = std::fs::remove_file(&path);
    assert_eq!(of(&vp, Some("Shop"), cx), ["z"]);
}

#[test]
fn a_picked_tile_stays_put_while_its_picture_is_in_sight() {
    assert_eq!(into_sight(0., 28., 260.), 0.);
    assert_eq!(into_sight(300., 328., 260.), 300.);
    assert_eq!(into_sight(0., 478., 260.), 478. + TILE_H - 260., "under the edge");
    assert_eq!(into_sight(0., 478., 100.), 478., "the top of one that does not fit");
    assert_eq!(into_sight(300., 178., 260.), 178., "over it");
}
