//! The updater on screen, FundaCAD 1's updates.ts: the check from Help or the timer, the offer as a toast, the
//! download, unsaved work asked about, the install and the restart. Every network and file step runs off the UI thread.

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gpui::*;

use super::update::{self, Asset, Channel, Outcome, Period, Release};
use super::update_install::{self as install, Fail};
use crate::i18n::{self, t, tr};
use crate::overlay::{self, Choice, Toast};
use crate::settings;

pub const VERSION: &str = env!("FUNDACAD_VERSION");
const PRODUCT: &str = "FundaCAD";
/// The timer looks again this often, so a changed setting or a laptop that slept is caught up soon.
const TICK: Duration = Duration::from_secs(60);
pub(super) const NO_SIZE: u64 = u64::MAX;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    /// Bytes so far and the whole size, [`NO_SIZE`] when the server did not say.
    Downloading(u64, u64),
    Installing,
}

#[derive(Default)]
pub struct State {
    pub phase: Phase,
    /// The release the last check found, offered again from Preferences.
    pub found: Option<Release>,
    /// What the last check said.
    pub said: Option<String>,
}

impl Global for State {}

/// The main window, where the unsaved work prompt shows before an update restarts the app.
struct Home(AnyWindowHandle);

impl Global for Home {}

pub fn set_home(window: AnyWindowHandle, cx: &mut App) {
    cx.set_global(Home(window));
}

pub fn state(cx: &App) -> Option<&State> {
    cx.try_global::<State>()
}

/// What a check found and said, once another channel is picked.
pub fn forget(cx: &mut App) {
    let state = cx.default_global::<State>();
    (state.found, state.said) = (None, None);
}

pub(super) fn set_phase(cx: &mut App, phase: Phase) {
    cx.default_global::<State>().phase = phase;
    cx.refresh_windows();
}

pub fn auto(cx: &App) -> bool {
    settings::get::<bool>(cx, update::SETTING).unwrap_or(true)
}

pub fn period(cx: &App) -> Period {
    Period::parse(settings::get::<String>(cx, update::PERIOD_KEY).as_deref())
}

pub fn channel(cx: &App) -> Channel {
    update::picked(settings::get::<String>(cx, update::CHANNEL_KEY).as_deref(), VERSION)
}

pub fn last_check() -> Option<u64> {
    settings::read::<u64>(update::LAST_KEY)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether this install replaces itself, else the hint the Updates page shows.
pub fn manual_reason() -> Option<String> {
    install::detect().err().map(|m| {
        t(match m {
            install::Manual::Package => "prefs.updates.manual.package",
            install::Manual::Flatpak => "prefs.updates.manual.flatpak",
            install::Manual::Folder => "prefs.updates.manual.folder",
            install::Manual::Apk => "prefs.updates.manual.apk",
        })
    })
}

fn on_android() -> bool {
    matches!(install::detect(), Ok(install::Target::Android { .. }))
}

/// The label of the button that installs a newer version. Android never starts the app again by itself.
pub fn install_label() -> String {
    t(if on_android() { "updates.downloadInstall" } else { "updates.restart" })
}

/// What an update does here that its button does not say.
pub fn install_hint() -> Option<String> {
    on_android().then(|| t("updates.androidAsks"))
}

pub(super) fn download_page(toast: Toast) -> Toast {
    toast.with_action("import", t("updates.downloadPage"), |_, cx| cx.open_url(update::DOWNLOAD_URL))
}

/// What a finished check shows. None for a quiet automatic check that found nothing.
pub fn toast_for(outcome: &Outcome, interactive: bool) -> Option<Toast> {
    let message = outcome.message(VERSION);
    Some(match outcome {
        Outcome::Newer(r) if r.asset.is_none() => {
            Toast::info(message).with_action("import", t("updates.download"), |_, cx| cx.open_url(update::DOWNLOAD_URL))
        }
        Outcome::Newer(r) if r.downgrade => {
            let r = r.clone();
            Toast::info(message)
                .with_action("history", t("updates.installOlder"), move |w, cx| confirm_older(r.clone(), w, cx))
        }
        Outcome::Newer(r) => {
            let r = r.clone();
            Toast::info(tr!("updates.available", product = PRODUCT, version = r.version.as_str())).with_action(
                "sync",
                install_label(),
                move |_, cx| start_install(r.clone(), cx),
            )
        }
        _ if !interactive => return None,
        Outcome::UpToDate | Outcome::NoRelease(_) | Outcome::NoApk(_) | Outcome::Behind(..) => Toast::info(message),
        Outcome::Offline(_) | Outcome::Failed(_) => download_page(Toast::warning(message)),
    })
}

fn ask(channel: Channel, cx: &mut App) -> Task<Outcome> {
    cx.background_executor().spawn(async move {
        let key = install::this_platform_key();
        let outcome = update::check(&*update::net(), VERSION, channel, key.as_deref());
        match install::detect() {
            Ok(install::Target::Android { code }) => outcome.on_android(code),
            _ => outcome,
        }
    })
}

/// Checks the picked channel. The task ends true when the feed answered.
pub fn check(interactive: bool, cx: &mut App) -> Task<bool> {
    if matches!(cx.default_global::<State>().phase, Phase::Downloading(..) | Phase::Installing) {
        if interactive {
            overlay::toast(cx, Toast::info(t("updates.downloading")));
        }
        return Task::ready(false);
    }
    set_phase(cx, Phase::Checking);
    let mut asked = channel(cx);
    let mut task = ask(asked, cx);
    cx.spawn(async move |cx| {
        let outcome = loop {
            let outcome = task.await;
            log::info!("update check of {}: {outcome:?}", asked.id());
            let now = cx.update(|cx| channel(cx));
            if now == asked {
                break outcome;
            }
            asked = now;
            task = cx.update(|cx| ask(now, cx));
        };
        let reached = outcome.reached();
        let _ = cx.update(|cx| {
            let s = cx.default_global::<State>();
            // Note: a download may have started from an earlier offer while this check ran, it keeps its phase.
            if s.phase == Phase::Checking {
                s.phase = Phase::Idle;
            }
            s.said = Some(outcome.message(VERSION));
            s.found = match &outcome {
                Outcome::Newer(r) => Some(r.clone()),
                _ => None,
            };
            if let Some(toast) = toast_for(&outcome, interactive) {
                overlay::toast(cx, toast);
            }
            cx.refresh_windows();
        });
        reached
    })
}

/// Help > Check for Updates and the Updates page's Check now.
pub fn check_now(cx: &mut App) {
    check(true, cx).detach();
}

/// The automatic check, from launch on: once per period across launches, an hour after a failure.
pub fn schedule(cx: &mut App, first_wait: Duration) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(first_wait).await;
        let (mut failed_at, mut reached) = (None, false);
        loop {
            let (on, period) = cx.update(|cx| (auto(cx), period(cx)));
            let now = now_secs();
            let due = on.then(|| update::next_due(period, last_check(), failed_at, reached, now)).flatten();
            if due.is_some_and(|d| d <= now) {
                let task = cx.update(|cx| check(false, cx));
                if task.await {
                    reached = true;
                    failed_at = None;
                    settings::write(update::LAST_KEY, &now);
                } else {
                    failed_at = Some(now);
                }
                continue;
            }
            cx.background_executor().timer(TICK).await;
        }
    })
    .detach();
}

fn confirm_older(release: Release, window: &mut Window, cx: &mut App) {
    let question = tr!("updates.olderTitle", channel = release.channel_label(), version = release.version.as_str());
    let choices = vec![
        Choice::danger(t("updates.installOlder")).icon("history").hint(if on_android() {
            tr!("updates.olderBodyDevice", product = PRODUCT, version = VERSION)
        } else {
            tr!("updates.olderBody", product = PRODUCT, version = VERSION)
        }),
        Choice::plain(t("common.cancel")),
    ];
    let answer = overlay::confirm(window, cx, question, choices);
    window
        .spawn(cx, async move |cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|_, cx| start_install(release, cx));
            }
        })
        .detach();
}

/// Offers what the last check found, from the Updates page.
pub fn install_found(window: &mut Window, cx: &mut App) {
    let Some(release) = cx.default_global::<State>().found.clone() else { return };
    if release.downgrade {
        confirm_older(release, window, cx);
    } else {
        start_install(release, cx);
    }
}

pub fn fail_toast(fail: &Fail) -> Toast {
    download_page(match fail {
        Fail::Download(why) => Toast::error(tr!("updates.downloadFailed", why = why)),
        Fail::Unverified(why) => {
            log::warn!("update refused: {why}");
            Toast::error(t("updates.unverified"))
        }
    })
}

/// Downloads and checks `release`, asks about unsaved work, installs it and starts the new version.
pub fn start_install(release: Release, cx: &mut App) {
    // An offer can stay on screen after another channel was picked.
    if release.channel != channel(cx) {
        check_now(cx);
        return;
    }
    let (Ok(target), Some(asset)) = (install::detect(), release.asset.clone()) else {
        cx.open_url(update::DOWNLOAD_URL);
        return;
    };
    let busy = cx.default_global::<State>().phase.clone();
    if busy != Phase::Idle {
        if let Some(text) = phase_text(&busy) {
            overlay::toast(cx, Toast::info(text));
        }
        return;
    }
    if let install::Target::Android { code } = target {
        super::update_android::start(release, asset, code, cx);
        return;
    }
    // A second press can come before the task below starts.
    set_phase(cx, Phase::Downloading(0, NO_SIZE));
    cx.spawn(async move |cx| {
        let Some((file, asset, key)) = fetch(asset, release.version.clone(), cx).await else { return };
        if !may_leave(cx).await {
            cx.update(kept);
            return;
        }
        let asked = cx.update(|cx| {
            set_phase(cx, Phase::Installing);
            overlay::toast(cx, Toast::info(t("updates.installing")));
            work(cx)
        });
        let version = release.version.clone();
        let installed = cx
            .background_executor()
            .spawn(async move {
                let check = |p: &std::path::Path| {
                    super::update_sig::verify_file(&key, &asset.signature, &install::expect(&asset, &version), p)
                };
                install::apply(&target, &file, &check)
            })
            .await;
        match installed {
            Ok(program) => {
                log::info!("updated to {}", release.version);
                restart(asked, move || install::relaunch(&program), cx).await;
            }
            Err(why) => cx.update(|cx| {
                log::warn!("update install failed: {why}");
                set_phase(cx, Phase::Idle);
                overlay::toast(cx, download_page(Toast::error(tr!("updates.installFailed", why = why))));
            }),
        }
    })
    .detach();
}

/// Ends an update the person stopped before it was installed.
pub(super) fn kept(cx: &mut App) {
    set_phase(cx, Phase::Idle);
    let kept = tr!("updates.kept", help = t("menu.help"), check = t("menu.help.checkUpdates"));
    overlay::toast(cx, Toast::warning(kept));
}

/// Downloads `asset` with its progress shown and checks it. None when that failed, which was said then.
pub(super) async fn fetch(
    asset: Asset,
    version: String,
    cx: &mut AsyncApp,
) -> Option<(PathBuf, Asset, super::update_sig::PublicKey)> {
    cx.update(|cx| {
        set_phase(cx, Phase::Downloading(0, NO_SIZE));
        overlay::toast(cx, Toast::info(t("updates.downloading")));
    });
    let (got, total) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(NO_SIZE)));
    let (g, tl) = (got.clone(), total.clone());
    let fetched = cx.background_executor().spawn(async move {
        let key = super::update_sig::shipped();
        install::fetch_verified(&*update::net(), &asset, &version, &key, &install::download_dir(), &mut |n, of| {
            g.store(n, Ordering::Relaxed);
            tl.store(of.unwrap_or(NO_SIZE), Ordering::Relaxed);
        })
        .map(|file| (file, asset, key))
    });
    let ticker = cx.spawn(async move |cx| loop {
        cx.background_executor().timer(Duration::from_millis(400)).await;
        let progress = Phase::Downloading(got.load(Ordering::Relaxed), total.load(Ordering::Relaxed));
        cx.update(|cx| set_phase(cx, progress));
    });
    let fetched = fetched.await;
    drop(ticker);
    fetched
        .inspect_err(|fail| {
            log::warn!("update download failed: {fail:?}");
            cx.update(|cx| {
                set_phase(cx, Phase::Idle);
                overlay::toast(cx, fail_toast(fail));
            });
        })
        .ok()
}

pub(super) fn work(cx: &App) -> Option<(u64, u64)> {
    Some(crate::files::work(&crate::files::current(cx)?, cx))
}

/// Starts the installed program with `start` and quits. Work done since `asked`, when the question before the install
/// was answered, is asked about again, and the app stays open with it when the user keeps it.
async fn restart(asked: Option<(u64, u64)>, start: impl FnOnce() -> Result<(), String>, cx: &mut AsyncApp) {
    let same = cx.update(|cx| work(cx) == asked);
    let started = match same || may_leave(cx).await {
        true => start(),
        false => Err("the user kept the open document".into()),
    };
    cx.update(|cx| match started {
        Ok(()) => {
            crate::recovery::give_up(cx);
            crate::display_fallback::quit(cx);
        }
        Err(why) => {
            log::warn!("updated but not restarted: {why}");
            set_phase(cx, Phase::Idle);
            cx.default_global::<State>().found = None;
            overlay::toast(cx, Toast::warning(tr!("updates.relaunchFailed", product = PRODUCT)));
        }
    });
}

pub(super) fn main_window(cx: &mut AsyncApp) -> Option<AsyncWindowContext> {
    cx.update(|cx| {
        let home = cx.try_global::<Home>()?.0;
        cx.update_window(home, |_, window, cx| window.to_async(cx)).ok()
    })
}

/// Unsaved work is asked about first, as closing the window does. Anything that stops the question being asked
/// counts as a no.
pub(super) async fn may_leave(cx: &mut AsyncApp) -> bool {
    let Some(mut cx) = main_window(cx) else {
        let dirty = cx.update(|cx| crate::files::current(cx).is_some_and(|f| f.read(cx).dirty()));
        return !dirty;
    };
    let Ok(files) = cx.update(|_, cx| crate::files::current(cx)) else { return false };
    match files {
        Some(files) => crate::files::may_leave(&files, &mut cx).await,
        None => true,
    }
}

/// The Updates page's line about the last check.
pub fn last_check_text(last: Option<u64>, now: u64) -> String {
    match last {
        None => t("prefs.updates.never"),
        Some(at) => {
            let days = now.saturating_sub(at) / (24 * 3600);
            if days == 0 {
                t("prefs.updates.checkedToday")
            } else {
                tr!("prefs.updates.checkedDays", n = days as i64)
            }
        }
    }
}

/// The Updates page's line about what is going on now, None when nothing is.
pub fn phase_text(phase: &Phase) -> Option<String> {
    match *phase {
        Phase::Idle => None,
        Phase::Checking => Some(t("updates.checking")),
        Phase::Downloading(got, total) if total != NO_SIZE && total > 0 => {
            Some(tr!("updates.downloadingPct", pct = (got.min(total) * 100 / total) as i64))
        }
        Phase::Downloading(..) => Some(t("updates.downloading")),
        Phase::Installing => Some(t("updates.installing")),
    }
}

pub fn channel_label(c: Channel) -> String {
    i18n::t(c.label_key())
}
