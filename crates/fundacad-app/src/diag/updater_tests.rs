use super::{fail_toast, last_check_text, phase_text, toast_for, Channel, Fail, Outcome, Phase, Release, NO_SIZE};
use crate::diag::update::Asset;

fn release(downgrade: bool, asset: bool) -> Release {
    let asset = asset.then(|| Asset { url: "u".into(), signature: "s".into(), ..Asset::default() });
    Release { version: "2.0.0".into(), channel: Channel::Stable, downgrade, asset }
}

fn shown(o: &Outcome, interactive: bool) -> Option<(String, Option<String>)> {
    toast_for(o, interactive).map(|t| (t.message.to_string(), t.action.map(|a| a.label.to_string())))
}

#[test]
fn a_found_update_offers_the_right_button() {
    let (_, action) = shown(&Outcome::Newer(release(false, true)), false).unwrap();
    assert_eq!(action.as_deref(), Some("Restart & update"));
    let (message, action) = shown(&Outcome::Newer(release(true, true)), false).unwrap();
    assert_eq!(action.as_deref(), Some("Install older version"));
    assert!(message.contains("older"), "{message}");
    let (_, action) = shown(&Outcome::Newer(release(false, false)), false).unwrap();
    assert_eq!(action.as_deref(), Some("Download"));
}

#[test]
fn an_automatic_check_is_quiet_unless_it_finds_something() {
    for o in [
        Outcome::UpToDate,
        Outcome::NoRelease(Channel::Rc),
        Outcome::NoApk("2.1.0".into()),
        Outcome::Behind(Channel::Rc, "2.1.0".into()),
        Outcome::Offline("x".into()),
        Outcome::Failed("x".into()),
    ] {
        assert!(toast_for(&o, false).is_none(), "{o:?}");
        assert!(toast_for(&o, true).is_some(), "{o:?}");
    }
    let failed = toast_for(&Outcome::Failed("GitHub answered 500".into()), true).unwrap();
    assert!(failed.message.contains("GitHub answered 500"));
    assert!(failed.action.is_some());
}

#[test]
fn a_failed_download_says_why_and_offers_the_page() {
    let t = fail_toast(&Fail::Download("the server answered 404".into()));
    assert!(t.message.contains("404"), "{}", t.message);
    assert_eq!(format!("{:?}", t.kind), "Error");
    let t = fail_toast(&Fail::Unverified("its signature does not match".into()));
    assert!(t.message.contains("signature"), "{}", t.message);
    assert_eq!(t.action.map(|a| a.label.to_string()).as_deref(), Some("Download page"));
}

#[test]
fn the_page_says_when_it_last_checked_and_what_it_does() {
    let day = 24 * 3600;
    assert_eq!(last_check_text(None, day), "Not checked yet");
    assert_eq!(last_check_text(Some(10 * day), 10 * day + 60), "Last checked today");
    assert_eq!(last_check_text(Some(day), 2 * day + 5), "Last checked 1 day ago");
    assert_eq!(last_check_text(Some(day), 9 * day), "Last checked 8 days ago");
    assert_eq!(phase_text(&Phase::Idle), None);
    assert_eq!(phase_text(&Phase::Downloading(50, 200)).as_deref(), Some("Downloading the update, 25%"));
    assert_eq!(phase_text(&Phase::Downloading(5, NO_SIZE)).as_deref(), Some("Downloading the update…"));
}

#[gpui::test]
fn work_done_while_an_update_installs_is_asked_about_before_the_restart(cx: &mut gpui::TestAppContext) {
    use crate::overlay::{asking, press, toasts};
    let Some((_files, viewport, cx)) = crate::shell::test_app::open(cx, None) else { return };
    cx.update(|window, cx| super::set_home(window.window_handle(), cx));
    let asked = cx.update(|_, cx| super::work(cx));
    let edit = |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), serde_json::json!({ "width": 12.5 }));
        Ok(())
    };
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.edit(edit, cx)).unwrap());
    cx.run_until_parked();
    let started = std::rc::Rc::new(std::cell::Cell::new(false));
    let start = started.clone();
    cx.update(|_, cx| {
        cx.spawn(async move |cx| {
            let start = move || {
                start.set(true);
                Ok(())
            };
            super::restart(asked, start, cx).await;
        })
        .detach();
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| asking(cx)).is_some() && !started.get(), "the restart took the new work with it");
    cx.update(|window, cx| press(window, cx, "escape"));
    cx.run_until_parked();
    assert!(!started.get());
    let said = cx.update(|_, cx| toasts(cx));
    assert!(said.iter().any(|t| t.contains("The update is installed")), "{said:?}");
}
