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
fn the_font_chip_walks_the_families_then_back_to_default() {
    let fonts = ["A".to_string(), "B".to_string()];
    assert_eq!(next_font(None, &fonts).as_deref(), Some("A"));
    assert_eq!(next_font(Some("A"), &fonts).as_deref(), Some("B"));
    assert_eq!(next_font(Some("B"), &fonts), None);
    assert_eq!(next_font(Some("gone"), &fonts), None);
    assert_eq!(next_font(None, &[]), None);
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
