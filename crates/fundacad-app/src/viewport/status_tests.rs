use gpui::{AppContext as _, TestAppContext};

use super::{Viewport, STATUS_HOLD};

#[gpui::test]
fn a_refusal_leaves_the_status_and_a_later_state_line_stays(app: &mut TestAppContext) {
    let v = app.update(|cx| cx.new(|_| Viewport::new()));
    v.update(app, |v, cx| v.refuse("That face cannot move".into(), cx));
    app.executor().advance_clock(STATUS_HOLD / 2);
    app.run_until_parked();
    assert!(v.read_with(app, |v, _| v.message.is_some()));
    app.executor().advance_clock(STATUS_HOLD);
    app.run_until_parked();
    assert_eq!(v.read_with(app, |v, _| v.message.clone()), None);

    v.update(app, |v, cx| {
        v.refuse("That face cannot move".into(), cx);
        v.message = Some("The engine did not start".into());
    });
    app.executor().advance_clock(STATUS_HOLD * 2);
    app.run_until_parked();
    assert_eq!(v.read_with(app, |v, _| v.message.clone()).as_deref(), Some("The engine did not start"));
}

#[gpui::test]
fn a_said_line_fades_without_taking_the_state_line(app: &mut TestAppContext) {
    let v = app.update(|cx| cx.new(|_| Viewport::new()));
    v.update(app, |v, cx| {
        v.message = Some("Building".into());
        v.say("Undid Fillet".into(), cx);
    });
    app.executor().advance_clock(STATUS_HOLD * 2);
    app.run_until_parked();
    v.read_with(app, |v, _| {
        assert_eq!(v.said, None);
        assert_eq!(v.message.as_deref(), Some("Building"));
    });
}
