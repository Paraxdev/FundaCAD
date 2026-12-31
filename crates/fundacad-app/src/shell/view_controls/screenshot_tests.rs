use std::time::Duration;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::{name_of, presets, width_of, Options, Preset, HOLD, NAME, WIDTH};
use crate::shell::regions::tests::bare;
use crate::shell::view_controls::Pop;
use crate::shell::Shell;

fn preset(name: &str) -> Preset {
    Preset { name: name.into(), options: Options::default() }
}

#[test]
fn a_width_or_a_name_that_cannot_be_used_says_why() {
    assert_eq!(width_of(" 1920 ", 4096), Ok(1920));
    for typed in ["", "wide", "12.5", "-5", "63", "4097"] {
        let why = width_of(typed, 4096).expect_err(typed);
        assert!(why.contains("64") && why.contains("4096"), "{why}");
    }
    let kept = [preset("Web shop")];
    assert_eq!(name_of(" Manual ", &kept), Ok("Manual".into()));
    assert!(name_of("  ", &kept).is_err());
    assert!(name_of("web SHOP", &kept).unwrap_err().contains("Web shop"));
}

#[test]
fn options_written_by_another_version_still_read() {
    let o: Options = serde_json::from_str(r#"{"transparent": true, "later": 3}"#).unwrap();
    assert_eq!(o, Options { transparent: true, ..Default::default() });
    let p = Preset { name: "Wide".into(), options: Options { times: None, width: 3000, ..Default::default() } };
    assert_eq!(serde_json::from_str::<Preset>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
}

fn is_open(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    let open = cx.update(|_, cx| shell.read(cx).view_ctl.is_open(Pop::Screenshot));
    assert_eq!(open, cx.debug_bounds("vc-pop-screenshot").is_some());
    open
}

fn told(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| crate::overlay::toasts(cx).len())
}

#[gpui::test]
fn a_click_takes_the_picture_and_holding_or_a_right_click_opens_the_options(app: &mut TestAppContext) {
    let (_, shell, cx) = bare(app);
    cx.run_until_parked();
    let at = cx.debug_bounds("vc-screenshot").expect("the button").center();

    // With no GPU here the picture ends in a warning, which is how the click shows.
    cx.simulate_click(at, Modifiers::none());
    assert!(!is_open(&shell, cx));
    assert_eq!(told(cx), 1);

    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.executor().advance_clock(HOLD + Duration::from_millis(50));
    assert!(is_open(&shell, cx));
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    assert!(is_open(&shell, cx), "letting go leaves the options open");
    assert_eq!(told(cx), 1, "a hold is no click");

    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert!(!is_open(&shell, cx), "a right click on the open options closes them");
    cx.executor().advance_clock(Duration::from_secs(1));
    std::thread::sleep(Duration::from_millis(450));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert!(is_open(&shell, cx));
}

#[gpui::test]
fn a_preset_is_named_applied_and_a_name_cannot_be_taken_twice(app: &mut TestAppContext) {
    let (_, shell, cx) = bare(app);
    cx.update(|window, cx| crate::commands::run("screenshot-options", window, cx));
    assert!(is_open(&shell, cx));
    let save = |name: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            shell.update(cx, |s, cx| {
                s.set_shot_text(NAME, name, window, cx);
                s.add_shot_preset(window, cx);
            })
        });
        cx.run_until_parked();
    };
    save("", cx);
    assert!(presets().is_empty());
    save("Shop", cx);
    cx.update(|_, cx| shell.update(cx, |s, cx| s.set_shot(|o| (o.times, o.transparent) = (None, true), cx)));
    cx.run_until_parked();
    save("shop", cx);
    assert_eq!(presets(), [preset("Shop")]);

    cx.update(|window, cx| shell.update(cx, |s, cx| s.set_shot_text(WIDTH, "many", window, cx)));
    save("Print", cx);
    assert_eq!(presets().len(), 1, "a width that cannot be used is not kept");
    cx.update(|window, cx| shell.update(cx, |s, cx| s.set_shot_text(WIDTH, "1200", window, cx)));
    save("Print", cx);
    let print = Options { times: None, width: 1200, transparent: true, ground: true };
    assert_eq!(presets()[1], Preset { name: "Print".into(), options: print });
}
