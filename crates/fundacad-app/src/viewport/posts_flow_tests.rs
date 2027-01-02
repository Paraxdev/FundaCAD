use super::*;

#[gpui::test]
fn posts_placed_by_hand_take_the_clicks_once_the_floor_is_picked(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    if !crate::plugins::view_hook::handles("screwBoss") {
        return eprintln!("skipped: the 3D Printing Toolbox is not built");
    }
    load(&v, cx, doc(&[]));
    let form = crate::plugins::forms::form("screwBoss").unwrap();
    cx.update(|_, cx| crate::shell::start_tool(&v, &form.tool, cx));
    settled(&v, cx);
    let (at, _) = spot(&v, cx, top_of("body1"));
    click(&v, cx, at);
    let (id, arm) = running(&v, cx).unwrap();
    assert_eq!(arm, Some("faces"), "the lid may follow");

    let step_id = id.clone();
    let by_hand = move |d: &mut crate::tools::Doc| {
        let mut f = crate::tools::feature(d, &step_id).unwrap().clone();
        f["place"] = json!("points");
        crate::tools::replace(d, &step_id, f)
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(by_hand, cx))).unwrap();
    settled(&v, cx);
    click(&v, cx, at);
    let f = step(&v, cx, &id);
    assert_eq!(f["faces"].as_array().unwrap().len(), 1, "the floor stays picked");
    assert_eq!(f["points"].as_array().unwrap().len(), 1, "{f}");
    click(&v, cx, at);
    assert_eq!(step(&v, cx, &id)["points"], json!([]), "a click on the post takes it away");
}

#[gpui::test]
fn a_tool_that_joins_two_faces_started_on_one_takes_the_click_on_the_other(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    if !crate::plugins::view_hook::handles("screwBoss") {
        return eprintln!("skipped: the 3D Printing Toolbox is not built");
    }
    load(&v, cx, doc(&[json!({"id": "e1", "type": "extrude", "sketch": "s1", "distance": 6.0, "operation": "new"})]));
    let (_, face) = spot(&v, cx, top_of("body1"));
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![face], cx)));
    let form = crate::plugins::forms::form("lipGroove").unwrap();
    cx.update(|_, cx| crate::shell::start_tool(&v, &form.tool, cx));
    settled(&v, cx);
    let (id, arm) = running(&v, cx).unwrap();
    assert_eq!(step(&v, cx, &id)["faces"].as_array().unwrap().len(), 1, "the selected face is taken");
    assert_eq!(arm, Some("faces"));
    let (other, _) = spot(&v, cx, |p| matches!(p, Pick::Face { body, .. } if body == "body2"));
    click(&v, cx, other);
    let faces = step(&v, cx, &id)["faces"].clone();
    assert_eq!((&faces[0]["body"], &faces[1]["body"]), (&json!("body1"), &json!("body2")));
}
