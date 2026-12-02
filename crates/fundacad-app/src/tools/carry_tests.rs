use super::carry::*;
use crate::i18n;

#[test]
fn only_a_fresh_extrude_or_press_pull_at_depth_offers_a_carry() {
    let cases: Vec<(&str, bool, bool)> = vec![
        ("extrude", false, false),
        ("press-pull", false, false),
        ("extrude", true, false),
        ("press-pull", false, true),
        ("shell", false, false),
        ("draft", false, false),
        ("move", false, false),
    ];
    let got: Vec<bool> = cases.iter().map(|(ty, re, pick)| offered(ty, *re, *pick)).collect();
    assert_eq!(got, vec![true, true, false, false, false, false, false]);
}

#[test]
fn an_extrude_still_following_asks_for_the_depth_first() {
    let got = [blocked("extrude", false), blocked("extrude", true), blocked("press-pull", false)];
    assert_eq!(got, [Some(i18n::t("carry.depthFirst")), None, None]);
}

#[test]
fn a_press_takes_an_edge_then_a_free_profile_then_a_face_not_pushed() {
    let got = [
        press_target(true, true, Some(false)),
        press_target(false, true, Some(false)),
        press_target(false, false, Some(false)),
        press_target(false, false, Some(true)),
        press_target(false, false, None),
    ];
    assert_eq!(got, [Some(Next::Edge), Some(Next::Profile), Some(Next::Face), None, None]);
}

#[test]
fn each_target_starts_its_tool_and_the_tool_commands_carry() {
    let tools: Vec<&str> = [Next::Profile, Next::Face, Next::Edge].into_iter().map(tool_of).collect();
    assert_eq!(tools, vec!["extrude", "presspull", "fillet"]);
    let ids = ["fillet", "chamfer", "presspull", "extrude", "shell", "draft"];
    let carried: Vec<bool> = ids.iter().map(|id| NEXT_TOOLS.contains(id)).collect();
    assert_eq!(carried, vec![true, true, true, true, false, false]);
    assert!(tools.iter().all(|t| super::TOOLS.iter().any(|x| x.id == *t)));
}

#[test]
fn a_zero_depth_makes_nothing_and_a_small_one_still_makes_a_step() {
    let got = [
        makes_nothing(Some(0.0)),
        makes_nothing(Some(-0.0)),
        makes_nothing(Some(0.25)),
        makes_nothing(Some(-3.5)),
        makes_nothing(None),
    ];
    assert_eq!(got, [true, true, false, false, false]);
}
