use std::prelude::v1::test;
use std::sync::Mutex;

use ed25519_dalek::SigningKey;

use super::*;
use crate::diag::update::CHANNEL_KEY;
use crate::diag::update_sig::tests::{sign, test_key};
use crate::overlay::{asking, press, press_toast, toasts};
use crate::settings::tests::temp_dir;

const OWN: u64 = 100_300;
const APK: &[u8] = b"the APK bytes";

std::thread_local! {
    /// The phone and the key an install started in the app gets on this thread.
    pub(super) static POSE: std::cell::RefCell<Option<Flow>> = const { std::cell::RefCell::new(None) };
}

struct Fake {
    free: u64,
    metered: bool,
    inspected: Option<(u64, bool, &'static str)>,
    allowed: bool,
    allows: bool,
    answer: Answer,
    did: Mutex<Vec<&'static str>>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            free: u64::MAX,
            metered: false,
            inspected: Some((OWN + 1, true, "2.9.0")),
            allowed: true,
            allows: true,
            answer: Answer::Installed,
            did: Mutex::default(),
        }
    }
}

impl Phone for Fake {
    fn free(&self) -> Option<u64> {
        Some(self.free)
    }
    fn metered(&self) -> bool {
        self.metered
    }
    fn inspect(&self, _: &Path) -> Option<(u64, bool, String)> {
        self.inspected.map(|(code, same, version)| (code, same, version.into()))
    }
    fn allowed(&self) -> bool {
        self.allowed
    }
    fn ask_allowed(&self) -> Later<bool> {
        let waits = settings::read::<Pending>(PENDING_KEY).is_some();
        self.did.lock().unwrap().push(if waits { "settings" } else { "settings without a record" });
        Box::pin(std::future::ready(self.allows))
    }
    fn install(&self, _: &Path) -> Later<Answer> {
        self.did.lock().unwrap().push("install");
        Box::pin(std::future::ready(self.answer.clone()))
    }
}

fn home<'a>(cx: &'a mut TestAppContext, name: &str) -> (&'a mut VisualTestContext, PathBuf, Entity<overlay::Overlay>) {
    let dir = temp_dir(name);
    settings::use_config_in(&dir);
    settings::use_dir(&dir);
    let (cx, overlay) = overlay::test_window(cx);
    cx.update(|window, cx| updater::set_home(window.window_handle(), cx));
    (cx, dir, overlay)
}

/// The release, its download checked as the real one is, and how `fake` takes it.
fn downloaded(fake: Fake, bytes: &[u8], dir: &Path) -> (Arc<Fake>, Flow, Release, PathBuf) {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let asset = Asset {
        url: "https://x/FundaCAD-2.9.0.apk".into(),
        signature: sign(&sk, APK, "FundaCAD-2.9.0.apk"),
        size: Some(60_000_000),
        code: Some(OWN + 1),
    };
    let release = Release { version: "2.9.0".into(), channel: Channel::Stable, downgrade: false, asset: Some(asset) };
    let run = install::download_dir().join(dir.file_name().unwrap());
    std::fs::create_dir_all(&run).unwrap();
    let file = run.join("FundaCAD-2.9.0.apk");
    std::fs::write(&file, bytes).unwrap();
    let fake = Arc::new(fake);
    let flow = Flow { phone: fake.clone(), key: test_key(&sk), own: OWN };
    (fake, flow, release, file)
}

/// Starts the install of a download that is there already.
fn install(cx: &mut VisualTestContext, flow: Flow, release: &Release, file: &Path) {
    let (release, file) = (release.clone(), file.to_path_buf());
    let asset = release.asset.clone().unwrap();
    cx.update(|_, cx| {
        cx.set_global(Ready(release.clone(), file));
        run(flow, release, asset, cx);
    });
    cx.run_until_parked();
}

/// Makes this an Android install whose next updates go to `flow`.
fn pose(cx: &mut VisualTestContext, flow: Flow) {
    install::POSE.set(Some(Target::Android { code: flow.own }));
    POSE.set(Some(flow));
    cx.update(|_, cx| settings::set(cx, CHANNEL_KEY, &Channel::Stable.id()));
}

fn key(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, cx| press(window, cx, key));
    cx.run_until_parked();
}

fn said(cx: &mut VisualTestContext) -> String {
    assert!(cx.update(|_, cx| asking(cx)).is_none());
    assert_eq!(cx.update(|_, cx| cx.default_global::<State>().phase.clone()), Phase::Idle);
    cx.update(|_, cx| {
        let error = overlay::notice(cx).map(|(message, _)| message);
        toasts(cx).into_iter().chain(error).map(|t| t.to_string()).collect::<Vec<_>>().join("\n")
    })
}

fn did(fake: &Fake) -> Vec<&'static str> {
    fake.did.lock().unwrap().clone()
}

#[gpui::test]
fn what_android_would_refuse_never_reaches_its_prompt(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-refused");
    for (inspected, bytes, why) in [
        (Some((OWN + 1, false, "2.9.0")), APK, "another key"),
        (Some((OWN, true, "2.9.0")), APK, "not newer"),
        (Some((OWN - 1, true, "2.9.0")), APK, "not newer"),
        (Some((OWN + 1, true, "2.0.0")), APK, "the file is version 2.0.0"),
        (Some((OWN + 2, true, "2.9.0")), APK, "another build"),
        (None, APK, "no Android app"),
        (Some((OWN + 1, true, "2.9.0")), b"other bytes!!".as_slice(), "signature"),
    ] {
        let (fake, flow, release, file) = downloaded(Fake { inspected, ..Fake::default() }, bytes, &dir);
        install(cx, flow, &release, &file);
        let said = said(cx);
        assert!(said.contains(why), "{said}");
        assert_eq!(did(&fake), [""; 0]);
        assert!(!file.exists(), "{why}: the useless download stayed");
    }
}

#[gpui::test]
fn each_answer_of_android_is_said_and_only_a_useless_file_goes(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-answers");
    for (answer, why, kept) in [
        (Answer::Declined, "was not installed", true),
        (Answer::NoAnswer, "did not say", true),
        (Answer::NoSpace, "300 MB", true),
        (Answer::Blocked, "blocked", true),
        (Answer::OtherKey, "another key", false),
        (Answer::Older, "not newer", false),
        (Answer::Unfit, "does not run", false),
        (Answer::Failed("parse error".into()), "parse error", false),
    ] {
        let (fake, flow, release, file) = downloaded(Fake { answer, ..Fake::default() }, APK, &dir);
        install(cx, flow, &release, &file);
        let said = said(cx);
        assert!(said.contains(why), "{said}");
        assert_eq!(did(&fake), ["install"]);
        assert_eq!(file.exists(), kept, "{why}");
    }
}

#[gpui::test]
fn the_permission_is_asked_for_once_and_the_install_goes_on(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-permission");
    let (fake, flow, release, file) = downloaded(Fake { allowed: false, ..Fake::default() }, APK, &dir);
    install(cx, flow.clone(), &release, &file);
    let (question, choices) = cx.update(|_, cx| asking(cx)).unwrap();
    assert!(question.contains("allow") && choices[0] == "Open settings", "{question} {choices:?}");
    key(cx, "escape");
    assert!(said(cx).contains("not installed") && did(&fake).is_empty());

    install(cx, flow, &release, &file);
    key(cx, "enter");
    assert_eq!(did(&fake), ["settings", "install"]);
    assert!(!settings::is_set(PENDING_KEY));

    let never = Fake { allowed: false, allows: false, ..Fake::default() };
    let (fake, flow, release, file) = downloaded(never, APK, &dir);
    install(cx, flow, &release, &file);
    key(cx, "enter");
    assert_eq!(did(&fake), ["settings"]);
    assert!(said(cx).contains("still does not allow") && file.exists());
}

#[gpui::test]
fn room_and_a_metered_connection_come_before_the_download(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-room");
    let try_it = |cx: &mut VisualTestContext, fake| {
        let (_, flow, release, _) = downloaded(fake, APK, &dir);
        let asset = release.asset.clone().unwrap();
        cx.update(|_, cx| run(flow, release, asset, cx));
        cx.run_until_parked();
    };
    try_it(cx, Fake { free: 299_000_000, metered: true, ..Fake::default() });
    assert!(said(cx).contains("300 MB of free space"));
    try_it(cx, Fake { metered: true, ..Fake::default() });
    let (question, _) = cx.update(|_, cx| asking(cx)).unwrap();
    assert!(question.contains("60 MB") && question.contains("metered"), "{question}");
    key(cx, "escape");
    said(cx);
}

#[gpui::test]
fn the_button_on_android_downloads_and_says_who_installs(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-button");
    let (fake, flow, release, file) = downloaded(Fake::default(), APK, &dir);
    assert_eq!((updater::install_label().as_str(), updater::install_hint()), ("Restart & update", None));
    pose(cx, flow);
    let toast = updater::toast_for(&crate::diag::update::Outcome::Newer(release.clone()), false).unwrap();
    let button = toast.action.unwrap();
    assert_eq!(button.label, "Download & install");
    assert!(updater::install_hint().unwrap().contains("Android asks"));
    cx.update(|window, cx| {
        cx.set_global(Ready(release, file));
        (button.run)(window, cx);
        (button.run)(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(did(&fake), ["install"], "two presses are one update");
}

#[gpui::test]
fn a_declined_update_can_be_tried_again_from_its_message(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-again");
    let (fake, flow, release, file) = downloaded(Fake { answer: Answer::Declined, ..Fake::default() }, APK, &dir);
    pose(cx, flow.clone());
    install(cx, flow, &release, &file);
    cx.update(|window, cx| press_toast(window, cx));
    cx.run_until_parked();
    assert_eq!(did(&fake), ["install", "install"]);
    let said = said(cx);
    assert!(!said.contains(&t("updates.downloading")), "{said}");
}

#[gpui::test]
fn an_update_android_interrupted_goes_on_after_the_question_about_the_work(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-go-on");
    let (fake, flow, release, file) = downloaded(Fake::default(), APK, &dir);
    pose(cx, flow.clone());
    cx.update(|window, cx| {
        let _ = overlay::confirm(window, cx, "Recover?", vec![Choice::primary("Yes")]);
        go_on_with(flow, release, file, cx);
    });
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert!(did(&fake).is_empty());
    cx.update(|_, cx| set_phase(cx, Phase::Checking));
    key(cx, "enter");
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert!(did(&fake).is_empty());
    cx.update(|_, cx| set_phase(cx, Phase::Idle));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(did(&fake), ["install"], "the check at the start ended the update");
}

#[gpui::test]
fn an_interrupted_update_stops_if_the_channel_changed(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-channel");
    let (fake, flow, release, file) = downloaded(Fake::default(), APK, &dir);
    pose(cx, flow.clone());
    cx.update(|_, cx| {
        set_phase(cx, Phase::Checking);
        go_on_with(flow, release, file, cx);
    });
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    cx.update(|_, cx| {
        settings::set(cx, CHANNEL_KEY, &Channel::Rc.id());
        set_phase(cx, Phase::Idle);
    });
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(did(&fake).is_empty());
    assert_eq!(cx.update(|_, cx| cx.default_global::<State>().phase.clone()), Phase::Idle);
}

#[test]
fn an_interrupted_update_goes_on_only_while_it_makes_sense() {
    let dir = temp_dir("apk-pending");
    let (_, _, release, file) = downloaded(Fake::default(), APK, &dir);
    let pending = || Pending::new(&release, &file).unwrap();
    let at = pending().at;
    assert_eq!(pending().read(OWN, at + 60), Some((release.clone(), file.clone())));
    assert_eq!(pending().read(OWN + 1, at + 60), None, "it is installed already");
    assert_eq!(pending().read(OWN, at + 3600), None);
    assert_eq!(pending().read(OWN, at - 60), None);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(pending().read(OWN, at + 60), None);
}

#[gpui::test]
fn unsaved_work_is_asked_about_before_android_ends_the_app(cx: &mut TestAppContext) {
    let (cx, dir, _overlay) = home(cx, "apk-work");
    let _files = cx.update(crate::files::tests::unsaved);
    let (fake, flow, release, file) = downloaded(Fake::default(), APK, &dir);
    install(cx, flow, &release, &file);
    assert!(cx.update(|_, cx| asking(cx)).is_some() && did(&fake).is_empty());
    key(cx, "escape");
    assert!(did(&fake).is_empty() && file.exists());
    assert!(said(cx).contains("not installed"));

    // Android may end the app as soon as the person is in its settings.
    let (fake, flow, release, file) = downloaded(Fake { allowed: false, ..Fake::default() }, APK, &dir);
    install(cx, flow, &release, &file);
    let asked = |cx: &mut VisualTestContext| cx.update(|_, cx| asking(cx)).map(|(_, choices)| choices[0].to_string());
    assert_eq!(asked(cx).as_deref(), Some("Save"));
    key(cx, "right");
    key(cx, "enter");
    assert_eq!(asked(cx).as_deref(), Some("Open settings"));
    key(cx, "enter");
    assert_eq!(did(&fake), ["settings", "install"]);
}
