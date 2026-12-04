use super::super::logic::tests::probe;
use super::super::logic::{Event, Logic, NoDocument, Setup};
use super::super::ui_tree::Strings;
use super::Running;

fn running() -> Running {
    let setup = Setup {
        id: "Test.Probe".into(),
        grants: Default::default(),
        assets: None,
        settings: None,
        broker: Box::new(NoDocument),
    };
    let mut logic = Logic::load(probe(), setup).unwrap();
    logic.activate("en").unwrap();
    Running::new("Test.Probe".into(), logic, Strings::default())
}

fn renders(r: &Running) -> String {
    r.logic.borrow_mut().as_mut().unwrap().render("renders").unwrap()
}

#[test]
fn a_stopped_plugin_takes_no_events_and_frees_its_instance() {
    let r = running();
    assert!(r.event(&Event::Command("count".into())).is_some());
    assert!(!r.stopped());
    r.stop();
    assert!(r.stopped());
    assert!(r.logic.borrow().is_none(), "the instance is dropped");
    assert!(r.event(&Event::Command("count".into())).is_none());
    assert!(r.settings_tree().is_none());
}

#[test]
fn the_settings_tree_is_rendered_again_only_after_an_event_or_invalidate() {
    let r = running();
    assert!(r.settings_tree().is_some());
    assert!(r.settings_tree().is_some());
    assert_eq!(renders(&r), "1", "the second frame used the cached tree");
    r.event(&Event::Command("count".into())).unwrap().0.unwrap();
    assert!(r.settings_tree().is_some());
    assert_eq!(renders(&r), "2");
}
