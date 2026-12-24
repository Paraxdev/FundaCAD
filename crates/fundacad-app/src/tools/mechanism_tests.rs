use serde_json::json;

use super::*;

fn axis(body: &str, x: f64) -> Value {
    json!({"kind": "edge", "by": "nearest", "body": body, "point": [x, -3.25, 7.5]})
}

/// The choice whose act is `act`.
fn take(d: &mut Draft, act: Act) -> Option<Value> {
    let i = d.choices().iter().position(|c| c.act == act).unwrap_or_else(|| panic!("{act:?} is offered"));
    d.choose(i)
}

fn join(d: &mut Draft, mode: Mode, a: &str, b: &str) {
    assert_eq!(take(d, Act::Kind(mode)), None);
    d.take_side(a, axis(a, 1.5)).unwrap();
    d.take_side(b, axis(b, -2.5)).unwrap();
}

fn acts(d: &Draft) -> Vec<Act> {
    d.choices().into_iter().map(|c| c.act).collect()
}

fn doc(f: Value) -> Doc {
    let d = json!({"features": [{"id": "f1", "type": "box"}, f], "parameters": {"swing": 33.0},
        "paramDefs": {"swing": {"expr": "33", "value": 33.0, "unit": "deg"}}});
    d.as_object().unwrap().clone()
}

#[test]
fn a_slider_crank_reads_as_the_first_app_wrote_it() {
    let mut d = Draft::default();
    d.take_ground("body3");
    join(&mut d, Mode::Revolute, "body1", "body3");
    join(&mut d, Mode::Revolute, "body2", "body1");
    join(&mut d, Mode::Slider, "body4", "body3");
    join(&mut d, Mode::Rigid, "body5", "body4");
    assert_eq!(take(&mut d, Act::Done), None);
    assert_eq!(
        acts(&d),
        [
            Act::Drive(Some("pin1".into())),
            Act::Drive(Some("pin2".into())),
            Act::Drive(Some("slide1".into())),
            Act::Drive(None)
        ],
        "a weld has nothing to drive"
    );
    let side = |b: &str, x: f64| json!({"body": b, "axis": axis(b, x)});
    let want = json!({"type": "mechanism", "ground": "body3", "drive": "slide1", "joints": [
        {"id": "pin1", "mode": "revolute", "a": side("body1", 1.5), "b": side("body3", -2.5)},
        {"id": "pin2", "mode": "revolute", "a": side("body2", 1.5), "b": side("body1", -2.5)},
        {"id": "slide1", "mode": "slider", "a": side("body4", 1.5), "b": side("body3", -2.5)},
        {"id": "weld1", "mode": "rigid", "a": side("body5", 1.5), "b": side("body4", -2.5)}]});
    let mut undriven = want.clone();
    undriven.as_object_mut().unwrap().remove("drive");
    assert_eq!(take(&mut d.clone(), Act::Drive(None)), Some(undriven));
    assert_eq!(take(&mut d, Act::Drive(Some("slide1".into()))), Some(want));
}

#[test]
fn done_comes_with_the_first_joint_and_welds_alone_need_no_drive() {
    let mut d = Draft::default();
    d.take_ground("body3");
    let kinds = Mode::ALL.map(Act::Kind).to_vec();
    assert_eq!(acts(&d), kinds);
    assert_eq!(d.choose(3), None, "no fourth choice yet");
    assert_eq!(d.step(), Step::Kind);
    join(&mut d, Mode::Rigid, "body1", "body3");
    assert_eq!(acts(&d), [kinds, vec![Act::Done]].concat());
    let made = take(&mut d, Act::Done).expect("done at once");
    assert_eq!((made.get("drive"), made["joints"].as_array().unwrap().len()), (None, 1));
}

#[test]
fn the_second_side_must_be_on_another_part() {
    let mut d = Draft::default();
    d.take_ground("body3");
    d.take_ground("body1");
    assert_eq!(d.ground(), Some("body3"), "the ground is given once");
    take(&mut d, Act::Kind(Mode::Slider));
    assert_eq!((d.step(), d.excluded()), (Step::Moves, None));
    d.take_side("body1", axis("body1", 4.0)).unwrap();
    assert_eq!((d.step(), d.excluded()), (Step::Joins, Some("body1")));
    let was = d.clone();
    assert_eq!(d.take_side("body1", axis("body1", 9.0)), Err(i18n::t("tool.mechanism.samePart")));
    assert_eq!(d, was, "it keeps waiting");
    let half = JointLine { id: "slide1".into(), mode: Mode::Slider, a: "body1".into(), b: None };
    assert_eq!(d.lines(), std::slice::from_ref(&half));
    d.take_side("body3", axis("body3", 9.0)).unwrap();
    assert_eq!((d.step(), d.lines()), (Step::Kind, vec![JointLine { b: Some("body3".into()), ..half }]));
}

#[test]
fn back_unwinds_a_pick_a_kind_a_joint_and_the_ground() {
    let mut d = Draft::default();
    d.take_ground("body3");
    let ground = d.clone();
    take(&mut d, Act::Kind(Mode::Revolute));
    let kind = d.clone();
    d.take_side("body1", axis("body1", 4.0)).unwrap();
    d.back();
    assert_eq!(d, kind);
    d.back();
    assert_eq!(d, ground);
    join(&mut d, Mode::Revolute, "body1", "body3");
    let one = d.clone();
    join(&mut d, Mode::Revolute, "body2", "body1");
    let two = d.clone();
    take(&mut d, Act::Done);
    d.back();
    assert_eq!(d, two, "from the drive only Done is taken back");
    d.back();
    assert_eq!(d, one);
    join(&mut d, Mode::Revolute, "body4", "body1");
    assert_eq!(d.lines()[1].id, "pin2", "its name is free again");
    d.back();
    d.back();
    assert_eq!(d, ground);
    d.back();
    d.back();
    assert_eq!(d, Draft::default());
}

#[test]
fn the_keys_walk_round_the_choices() {
    let mut d = Draft::default();
    d.walk(true);
    assert_eq!(d.at, 0, "nothing to walk");
    d.take_ground("body3");
    d.walk(false);
    assert_eq!(d.at, 2);
    d.walk(true);
    d.walk(true);
    assert_eq!(d.at, 1);
    d.choose(1);
    assert_eq!((d.at, d.step()), (0, Step::Moves));
}

#[test]
fn joint_names_take_the_first_free_number_of_their_kind() {
    let joints = [json!({"id": "pin1"}), json!({"id": "pin3"}), json!({"id": "weld1"})];
    assert_eq!(Mode::ALL.map(|m| next_joint_id(&joints, m)), ["pin2", "slide1", "weld2"]);
}

#[test]
fn the_drive_reads_the_field_of_its_joint() {
    let f = |extra: Value| {
        let mut f = json!({"id": "f2", "type": "mechanism", "ground": "body3", "joints": [
            {"id": "pin1", "mode": "revolute"}, {"id": "slide1", "mode": "slider"}, {"id": "weld1", "mode": "rigid"}]});
        f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        f
    };
    assert_eq!(drive_of(&f(json!({"drive": "pin1", "angle": -12.5, "offset": 3}))), Some(("angle", Some(-12.5))));
    assert_eq!(drive_of(&f(json!({"drive": "slide1", "angle": -12.5}))), Some(("offset", None)));
    assert_eq!(drive_of(&f(json!({"drive": "slide1", "offset": 0}))), Some(("offset", Some(0.0))));
    assert_eq!(drive_of(&f(json!({"angle": 4}))), None);
    assert_eq!(drive_of(&f(json!({"drive": "weld1", "angle": 4}))), None);
    assert_eq!(drive_of(&f(json!({"drive": "gone", "angle": 4}))), None);
    assert_eq!(drive_of(&json!({"type": "joint", "mode": "revolute", "angle": 4})), None);
}

#[test]
fn only_the_build_says_where_an_unset_drive_stands() {
    let result = json!({"datumMarks": {"f2": {"value": 41.25}, "f3": {}}});
    let at = |id: &str| stands_at(result.as_object().unwrap(), id);
    assert_eq!((at("f2"), at("f3"), at("f4")), (Some(41.25), None, None));
    assert_eq!(stands_at(&Map::new(), "f2"), None);
}

#[test]
fn the_drive_writes_zero_and_the_parameter_that_holds_it() {
    let mech = json!({"id": "f2", "type": "mechanism", "angle": 33.0});
    let mut d = doc(mech.clone());
    set_drive(&mut d, "f2", "angle", 0.0, None).unwrap();
    assert_eq!(d["features"][1]["angle"], json!(0.0), "0 is a place, not the lack of one");
    assert_eq!(d["parameters"]["swing"], json!(33.0));

    let mut d = doc(mech);
    set_drive(&mut d, "f2", "angle", -71.5, Some("swing")).unwrap();
    assert_eq!((&d["features"][1]["angle"], &d["parameters"]["swing"]), (&json!(-71.5), &json!(-71.5)));
    assert!(set_drive(&mut d, "f9", "angle", 1.0, None).is_err());
}
