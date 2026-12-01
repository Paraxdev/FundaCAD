use super::{ProjectUi, Valve, STREAK};

fn tripped(ui: &mut ProjectUi, changes: u64) {
    for _ in 0..STREAK {
        assert_eq!(ui.valve(changes, true), Valve::Apply);
        ui.streak += 1;
    }
    assert_eq!(ui.valve(changes, true), Valve::Paused);
    assert_eq!(ui.valve(changes, true), Valve::Skip);
}

#[test]
fn a_flapping_projection_pauses_once_and_a_persons_edit_rearms_it() {
    let mut ui = ProjectUi::default();
    tripped(&mut ui, 0);
    assert_eq!(ui.valve(1, true), Valve::Apply);
    tripped(&mut ui, 1);
}

#[test]
fn a_quiet_rebuild_rearms_the_valve() {
    let mut ui = ProjectUi::default();
    tripped(&mut ui, 0);
    assert_eq!(ui.valve(0, false), Valve::Skip);
    assert_eq!(ui.valve(0, true), Valve::Apply);
}
