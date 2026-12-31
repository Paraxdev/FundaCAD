use fundacad_client::Doc;
use serde_json::json;

use super::{at_hand, materials};
use crate::overlay::MenuRow;
use crate::viewport::material;

#[test]
fn the_menu_names_what_is_worn_and_the_users_own_and_not_the_shipped_library() {
    let doc = |assigned| -> Doc { json!({ "bodyMaterial": { "body1": assigned } }).as_object().unwrap().clone() };
    let mut library = material::library(None);
    let shipped = material::id_of(&library[0]).unwrap().to_string();
    library.push(json!({ "id": "mine", "name": "Mine", "color": "#102030" }));
    let ids = |doc: &Doc| -> Vec<String> {
        at_hand(Some(doc), library.clone()).iter().filter_map(material::id_of).map(str::to_string).collect()
    };
    assert_eq!(ids(&doc("mine")), ["mine"]);
    assert_eq!(ids(&doc(shipped.as_str())), [shipped.as_str(), "mine"]);
}

#[test]
fn a_material_from_the_menu_dresses_every_body_in_one_step() {
    use crate::shell::test_app::{open_shell, wait};
    use gpui::Modifiers;

    let mut app = gpui::TestAppContext::single();
    let Some((_, v, _, cx)) = open_shell(&mut app, None) else { return };
    wait("a new document", cx, |cx| v.read(cx).doc().is_some());
    let mine = json!({ "id": "mine", "name": "Mine", "color": "#102030" });
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(
                move |d| {
                    d.insert("materials".into(), json!([mine]));
                    d.insert("faceMaterials".into(), json!({ "a#0": "mine" }));
                    Ok(())
                },
                cx,
            )
            .unwrap()
        })
    });
    let bodies = ["a".to_string(), "b".to_string()];
    let rows = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| match materials(&v, &bodies, Default::default(), cx) {
            MenuRow::Submenu { label, rows } => (label.to_string(), rows),
            _ => panic!("materials is a submenu"),
        })
    };
    let item = |rows: &[MenuRow], label: &str| {
        rows.iter().find_map(|r| match r {
            MenuRow::Item(i) if i.label == label => Some(i.clone()),
            _ => None,
        })
    };
    let press = |label: &str, cx: &mut gpui::VisualTestContext| {
        let row = item(&rows(cx).1, label).unwrap();
        cx.update(|window, cx| crate::overlay::open_menu(window, cx, Default::default(), vec![MenuRow::Item(row)]));
        let at = cx.debug_bounds(Box::leak(format!("menu-{label}").into_boxed_str())).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
    };
    let worn = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| bodies.each_ref().map(|b| material::body_material(v.read(cx).doc().unwrap(), b)))
    };

    let (label, before) = rows(cx);
    assert_eq!(label, "Material for 2 bodies");
    assert!(item(&before, "None").unwrap().disabled);
    press("Mine", cx);
    assert_eq!(worn(cx), [Some("mine".to_string()), Some("mine".to_string())]);
    let after = rows(cx).1;
    assert_eq!(item(&after, "Mine").unwrap().checked, Some(true));
    assert!(!item(&after, "None").unwrap().disabled);
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(worn(cx), [None, None]);

    press("Clear 1 dressed face", cx);
    assert!(item(&rows(cx).1, "Clear 1 dressed face").is_none());
}
