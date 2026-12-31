use super::{Mode, RailState};

fn rail(mode: Mode, hover: bool) -> RailState {
    RailState { mode: Some(mode), over: Some(hover), ..Default::default() }
}

#[test]
fn a_selection_or_a_sketch_names_its_tools_at_rest() {
    assert!(rail(Mode::Selection, false).show_names(false));
    assert!(rail(Mode::Sketch, false).show_names(false));
}

#[test]
fn the_model_rail_names_its_tools_on_hover_only() {
    assert!(!rail(Mode::Model, false).show_names(false));
    assert!(rail(Mode::Model, true).show_names(false));
    assert!(!rail(Mode::Running, false).show_names(false));
}

#[test]
fn the_phone_introduces_the_model_rail_then_follows_the_pointer() {
    let mut r = RailState { mode: Some(Mode::Model), ..Default::default() };
    assert!(r.show_names(true));
    assert!(!r.show_names(false));
    r.over = Some(false);
    assert!(!r.show_names(true));
    r.over = Some(true);
    assert!(r.show_names(true));
    r.covered = true;
    assert!(!r.show_names(true));
    r.covered = false;
    assert!(r.show_names(true));
    r.open = Some("create".into());
    assert!(!r.show_names(true));
    r.open = None;
    r.over = Some(false);
    r.opened_document();
    assert!(r.show_names(true));
}

#[test]
fn the_phone_keeps_names_out_of_sketches_and_running_tools() {
    for mode in [Mode::Sketch, Mode::Running] {
        assert!(!rail(mode, true).show_names(true));
        assert!(!rail(mode, false).show_names(true));
    }
    assert!(rail(Mode::Selection, true).show_names(true));
    assert!(!rail(Mode::Selection, false).show_names(true));
}
