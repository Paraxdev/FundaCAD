use super::{walk_act, walk_order, walk_step, Act};

#[test]
fn the_walk_runs_largest_first_a_tie_by_x_then_y_then_input_order() {
    assert_eq!(walk_order(&[]), Vec::<usize>::new());
    assert_eq!(walk_order(&[(12.5, [3.0, -7.0, 2.0])]), vec![0]);
    let areas = [
        (40.0, [5.0, 2.0, 1.5]),
        (96.25, [-3.0, 8.0, 1.5]),
        (40.0, [-1.5, 9.0, 1.5]),
        (40.0, [-1.5, 4.0, 1.5]),
        (40.0 + 1e-12, [-1.5, 4.0, 1.5]),
        (310.0, [12.0, -6.0, 1.5]),
    ];
    assert_eq!(walk_order(&areas), vec![5, 1, 3, 4, 2, 0]);
}

#[test]
fn a_step_wraps_and_nothing_lit_starts_at_either_end() {
    assert_eq!(walk_step(0, None, false), None);
    assert_eq!(walk_step(1, None, true), Some(0));
    assert_eq!(walk_step(1, Some(0), false), Some(0));
    assert_eq!(walk_step(4, None, false), Some(0));
    assert_eq!(walk_step(4, None, true), Some(3));
    assert_eq!(walk_step(4, Some(1), false), Some(2));
    assert_eq!(walk_step(4, Some(3), false), Some(0));
    assert_eq!(walk_step(4, Some(0), true), Some(3));
    assert_eq!(walk_step(4, Some(2), true), Some(1));
}

#[test]
fn tab_lights_the_next_profile_and_is_left_to_the_page_with_none() {
    assert_eq!(walk_act("tab", false, 0, None, false, false), Act::Pass);
    assert_eq!(walk_act("tab", false, 3, None, false, false), Act::Light(0));
    assert_eq!(walk_act("tab", true, 3, None, false, false), Act::Light(2));
    assert_eq!(walk_act("tab", false, 3, Some(2), false, true), Act::Light(0));
    assert_eq!(walk_act("tab", true, 3, Some(1), false, true), Act::Light(0));
}

#[test]
fn space_adds_the_lit_profile_and_says_so_when_the_lit_one_went_away() {
    assert_eq!(walk_act("space", false, 3, Some(1), false, false), Act::Toggle(1));
    assert_eq!(walk_act("space", false, 3, Some(1), false, true), Act::Toggle(1));
    assert_eq!(walk_act("space", false, 3, None, true, false), Act::NoneLit);
    assert_eq!(walk_act("space", false, 3, None, false, false), Act::Pass);
    assert_eq!(walk_act("space", true, 3, Some(1), false, false), Act::Pass);
}

#[test]
fn enter_takes_the_lit_profile_when_none_is_picked_else_begins_the_drag() {
    assert_eq!(walk_act("enter", false, 3, Some(2), false, false), Act::Take(2));
    assert_eq!(walk_act("enter", false, 3, None, false, false), Act::NoneLit);
    assert_eq!(walk_act("enter", false, 3, None, true, false), Act::NoneLit);
    assert_eq!(walk_act("enter", false, 3, Some(2), false, true), Act::Drag);
    assert_eq!(walk_act("enter", false, 0, None, false, true), Act::Drag);
    assert_eq!(walk_act("enter", true, 3, Some(2), false, true), Act::Pass);
    assert_eq!(walk_act("escape", false, 3, Some(2), false, true), Act::Pass);
}
