use super::{Mode, RailState};

fn rail(mode: Mode, hover: bool) -> RailState {
    RailState { mode: Some(mode), hover, ..Default::default() }
}

#[test]
fn a_selection_or_a_sketch_names_its_tools_at_rest() {
    assert!(rail(Mode::Selection, false).labels());
    assert!(rail(Mode::Sketch, false).labels());
}

#[test]
fn the_model_rail_names_its_tools_on_hover_only() {
    assert!(!rail(Mode::Model, false).labels());
    assert!(rail(Mode::Model, true).labels());
    assert!(!rail(Mode::Running, false).labels());
}
