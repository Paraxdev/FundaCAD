use glam::DVec2;
use serde_json::{json, Value};

use super::*;
use crate::sketch::{add_sketch, Editor};

fn rect(id: &str, x: f64, y: f64, width: f64, height: f64) -> Entity {
    Entity::Rectangle { id: id.into(), x, y, width, height, angle: 0. }
}

#[test]
fn a_click_builds_a_left_aligned_text_at_the_point() {
    let (p, mut v) = Placement::new("text1".into(), DVec2::new(3., 4.), None, false, 0.);
    v.text = "Hi".into();
    assert_eq!(
        p.build(&v),
        json!({"type":"text","id":"text1","text":"Hi","x":3.0,"y":4.0,"height":10.0,"style":"regular","align":"left","angle":0.0})
    );
}

#[test]
fn a_box_centres_the_text_and_keeps_its_width() {
    let b = TextBox { x: 10., y: 20., width: 30. };
    let (p, mut v) = Placement::new("t".into(), DVec2::ZERO, Some(b), true, 90.);
    assert_eq!((v.align, v.box_width), ("center", 30.));
    v.text = "A".into();
    v.bold = true;
    v.italic = true;
    v.align = "right";
    v.box_width = 0.;
    v.font = Some("Liberation Sans".into());
    let e = p.build(&v);
    assert_eq!((e["x"].as_f64(), e["y"].as_f64()), (Some(10.), Some(20.)));
    assert_eq!(e["align"], "center");
    assert_eq!(e["boxWidth"], 30.0);
    assert_eq!(e["style"], "bolditalic");
    assert_eq!(e["angle"], 90.0);
    assert_eq!(e["font"], "Liberation Sans");
    assert_eq!(e["construction"], true);
}

#[test]
fn editing_takes_the_view_angle_back_out_and_keeps_path_fields() {
    let stored = json!({"type":"text","id":"t9","text":"X","x":1,"y":2,"height":5,"style":"italic",
        "align":"right","angle":100,"pathRef":"l1","positionOnPath":0.5});
    let (p, v) = Placement::edit(&stored, 90.).unwrap();
    assert_eq!((v.angle, v.italic, v.bold, v.align, v.height), (10., true, false, "right", 5.));
    let e = p.build(&v);
    assert_eq!((e["angle"].as_f64(), e["id"].as_str()), (Some(100.), Some("t9")));
    assert_eq!((e["pathRef"].as_str(), e["positionOnPath"].as_f64()), (Some("l1"), Some(0.5)));
    assert!(Placement::edit(&json!({"type":"line","id":"l"}), 0.).is_none());
}

#[test]
fn the_smallest_rectangle_holding_the_point_wins() {
    let es = [rect("big", 0., 0., 100., 100.), rect("small", 5., 5., 20., 10.), rect("off", 80., 80., 4., 4.)];
    assert_eq!(rect_containing(&es, DVec2::new(6., 6.), 0.), Some(TextBox { x: 5., y: 5., width: 20. }));
    assert_eq!(rect_containing(&es, DVec2::new(-40., 0.), 0.).map(|b| b.width), Some(100.));
    let turned = rect_containing(&es, DVec2::new(6., 6.), std::f64::consts::FRAC_PI_2).unwrap();
    assert!((turned.width - 10.).abs() < 1e-9);
    assert_eq!(rect_containing(&es, DVec2::new(500., 0.), 0.), None);
}

#[test]
fn a_drag_is_a_box_only_past_a_millimetre_each_way() {
    assert_eq!(drag_box(DVec2::ZERO, DVec2::new(20., 10.), 0.), Some(TextBox { x: 10., y: 5., width: 20. }));
    assert_eq!(drag_box(DVec2::ZERO, DVec2::new(20., 0.5), 0.), None);
    assert_eq!(drag_box(DVec2::ZERO, DVec2::new(0.5, 0.5), 0.), None);
}

#[test]
fn the_cache_key_follows_content_not_place() {
    let a = json!({"type":"text","id":"a","text":"Hi","x":0,"y":0,"height":10});
    let mut moved = a.clone();
    moved["x"] = json!(50);
    moved["id"] = json!("b");
    assert_eq!(cache_key(&a), cache_key(&moved));
    for (k, v) in [("text", json!("Ho")), ("height", json!(12)), ("style", json!("bold")), ("angle", json!(5))] {
        let mut c = a.clone();
        c[k] = v;
        assert_ne!(cache_key(&a), cache_key(&c), "{k}");
    }
    let mut regular = a.clone();
    regular["style"] = json!("regular");
    assert_eq!(cache_key(&a), cache_key(&regular));
    assert_eq!(at_origin(&moved)["x"], 0.0);
}

#[test]
fn outlines_read_outers_and_holes() {
    let reply = json!({"faces":[{"outer":[[0,0],[1,0],[1,1],[0,0]],"holes":[[[0.2,0.2],[0.4,0.2],[0.2,0.2]]]}]});
    let o = outlines(&reply);
    assert_eq!(o.len(), 2);
    assert_eq!(o[0][1], DVec2::new(1., 0.));
    assert!(outlines(&Value::Null).is_empty());
}

#[test]
fn commit_adds_then_replaces_and_refuses_blank_text() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let sid = add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, &sid).unwrap();
    let id = e.text_id();
    let (p, mut v) = Placement::new(id.clone(), DVec2::ZERO, None, false, 0.);
    assert!(e.text_commit(p.build(&v)).is_none());
    v.text = "One".into();
    assert!(e.text_commit(p.build(&v)).is_some());
    v.text = "Two".into();
    assert!(e.text_commit(p.build(&v)).is_some());
    let texts: Vec<_> = e.entities.iter().filter(|x| x["type"] == "text").collect();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0]["text"], "Two");
    assert_ne!(e.text_id(), id);
}

#[test]
fn the_font_menu_leads_with_the_default_and_keeps_a_font_no_longer_listed() {
    let fonts = ["A".to_string(), "B".to_string()];
    assert_eq!(font_menu(None, &fonts), vec![None, Some("A".into()), Some("B".into())]);
    assert_eq!(font_menu(Some("B"), &fonts).len(), 3);
    assert_eq!(font_menu(Some("gone"), &fonts).last(), Some(&Some("gone".to_string())));
    assert_eq!(font_menu(None, &[]), vec![None]);
}

#[test]
fn a_typed_field_sets_its_value_or_is_refused() {
    let mut v = Values::default();
    assert!(set_field(&mut v, 0, " Hi ").is_ok());
    assert_eq!(v.text, " Hi ");
    assert!(set_field(&mut v, 1, "4.5").is_ok());
    assert_eq!(v.height, 4.5);
    assert!(set_field(&mut v, 1, "0").is_err());
    assert!(set_field(&mut v, 1, "x").is_err());
    assert_eq!(v.height, 4.5);
    assert!(set_field(&mut v, 1, "").is_ok());
    assert_eq!(v.height, 10.);
    assert!(set_field(&mut v, 2, "-30").is_ok());
    assert_eq!(v.angle, -30.);
    assert!(set_field(&mut v, 3, "25").is_ok());
    assert_eq!(v.box_width, 25.);
    assert!(set_field(&mut v, 3, "").is_ok());
    assert_eq!(v.box_width, 0.);
    assert!(set_field(&mut v, 3, "-1").is_err());
    assert!(set_field(&mut v, 2, "inf").is_err());
    assert!(set_field(&mut v, 1, "1 in").is_ok());
    assert!((v.height - 25.4).abs() < 1e-9);
    assert!(set_field(&mut v, 1, "2,5").is_ok());
    assert_eq!(v.height, 2.5);
    assert!(set_field(&mut v, 2, "45°").is_ok());
    assert_eq!(v.angle, 45.);
    assert!(set_field(&mut v, 2, "45mm").is_err());
}

#[test]
fn a_failed_ask_waits_longer_each_time_and_clears_on_success() {
    let mut b = Backoff::default();
    let t0 = std::time::Instant::now();
    assert!(b.ready("k", t0));
    assert_eq!(b.fail("k", t0).as_millis(), 500);
    assert!(!b.ready("k", t0));
    assert!(b.ready("other", t0));
    let t1 = t0 + std::time::Duration::from_millis(500);
    assert!(b.ready("k", t1));
    assert_eq!(b.fail("k", t1).as_millis(), 1000);
    for _ in 0..20 {
        b.fail("k", t1);
    }
    assert_eq!(b.fail("k", t1).as_secs(), 30);
    b.ok("k");
    assert!(b.ready("k", t1));
}

#[test]
fn a_two_line_text_reaches_the_entity_and_the_outline_request_whole() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let sid = add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, &sid).unwrap();
    let (p, mut v) = Placement::new(e.text_id(), DVec2::ZERO, None, false, 0.);
    set_field(&mut v, 0, "Line one\nLine two").unwrap();
    let built = p.build(&v);
    assert_eq!(built["text"], "Line one\nLine two");
    assert_eq!(at_origin(&built)["text"], "Line one\nLine two");
    let mut flat = built.clone();
    flat["text"] = json!("Line one Line two");
    assert_ne!(cache_key(&built), cache_key(&flat));
    assert!(e.text_commit(built).is_some());
    let stored = e.entities.iter().find(|x| x["type"] == "text").unwrap();
    assert_eq!(stored["text"], "Line one\nLine two");
}

fn texts(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    let turn = |x: &Value, q: DVec2| DVec2::from_angle(num(&x["angle"]).to_radians()).rotate(q);
    let loops = |x: &Value| {
        let bar =
            |a: f64| [(a, 0.), (a + 4., 0.), (a + 4., 9.), (a, 9.)].map(|(u, w)| turn(x, DVec2::new(u, w))).to_vec();
        vec![bar(0.), bar(16.)]
    };
    let made = e.entities.iter().filter(|x| x["type"] == "text").map(|x| (cache_key(x), loops(x))).collect();
    e.texts = std::sync::Arc::new(made);
    e
}

fn slanted() -> Value {
    json!({"type": "text", "id": "text1", "text": "II", "x": 13.5, "y": -6.25, "height": 9, "angle": 30, "boxWidth": 24})
}

fn on(u: f64, w: f64) -> DVec2 {
    DVec2::new(13.5, -6.25) + DVec2::from_angle(30f64.to_radians()).rotate(DVec2::new(u, w))
}

#[test]
fn a_click_between_the_letters_of_a_turned_text_takes_it_and_a_curve_there_wins() {
    let mut e =
        texts(json!([slanted(), {"id": "c1", "type": "circle", "x": on(10., 4.).x, "y": on(10., 4.).y, "radius": 2}]));
    e.click(on(7., 7.5), 10.);
    assert_eq!(e.selected, ["text1"]);
    e.click(on(12., 4.), 10.);
    assert_eq!(e.selected, ["c1"]);
    e.click(on(-3., 3.), 10.);
    assert!(e.selected.is_empty(), "beside the turned block, inside its upright bounds");
    e.click(on(18., 1.), 10.);
    let name = crate::sketch::dims::shape_name(&e.entities, "text1");
    assert_eq!(e.delete_selected(), Some(crate::i18n::tr!("step.label.delete", n = 1, step = name)));
    assert_eq!(e.entities.len(), 1);
}

#[test]
fn a_text_is_boxed_by_every_letter() {
    let e = texts(json!([slanted()]));
    let o = e.outlines();
    assert_eq!((o.len(), o[0].0.as_str(), o[0].1.len()), (1, "text1", 10));
    assert!(o[0].1[0].distance(on(0., 0.)) < 1e-9 && o[0].1[4].distance(on(0., 0.)) < 1e-9);
    assert!(o[0].1[7].distance(on(20., 9.)) < 1e-9);
}

#[test]
fn move_rotate_and_scale_carry_a_text_and_its_preview() {
    use crate::sketch::modify::Similarity;
    let mut e = texts(json!([slanted()]));
    e.selected = vec!["text1".into()];
    e.arm(Tool::Move);
    assert!(e.gizmo_shows());
    let (lo, hi) = e.movable_box().unwrap();
    assert!((lo.x - on(0., 9.).x).abs() < 1e-9 && (hi.y - on(20., 9.).y).abs() < 1e-9, "{lo} {hi}");
    let s = Similarity { pivot: DVec2::new(2., 3.), f: 2., angle: 40., t: DVec2::new(5., -7.) };
    let to = |q: DVec2| DVec2::new(7., -4.) + DVec2::from_angle(40f64.to_radians()).rotate(q - DVec2::new(2., 3.)) * 2.;
    e.gizmo = Some(s);
    let shown = e.text_previews();
    assert_eq!(shown.len(), 2);
    assert!(shown[1][2].distance(to(on(20., 9.))) < 1e-9, "{}", shown[1][2]);
    assert!(e.gizmo_apply(s, false).is_some());
    let x = &e.entities[0];
    assert!(anchor(x).distance(to(DVec2::new(13.5, -6.25))) < 1e-9, "{x}");
    assert_eq!((num(&x["angle"]).round(), num(&x["height"]), num(&x["boxWidth"])), (70., 18., 48.));
    assert_eq!((x["text"].as_str(), x["id"].as_str()), (Some("II"), Some("text1")));
}

#[test]
fn a_mirror_takes_a_text_and_keeps_it_readable() {
    let mut e = texts(json!([slanted(), {"id": "l1", "type": "line", "x1": -3, "y1": -20, "x2": -3, "y2": 20}]));
    e.arm(Tool::Mirror);
    e.click(on(7., 4.), 10.);
    e.mirror_activate(true);
    e.click(DVec2::new(-3., 11.), 10.);
    let shown = e.text_previews();
    assert!(shown[0][1].distance(on(4., 0.) - DVec2::new(33., 0.)) < 1e-9, "{}", shown[0][1]);
    assert!(e.mirror_key("enter").is_some());
    let made = e.entities.last().unwrap();
    assert_eq!(
        (made["type"].as_str(), num(&made["x"]), num(&made["y"]), num(&made["angle"])),
        (Some("text"), -19.5, -6.25, 30.)
    );
    assert_eq!(e.entities.len(), 3);
}
