//! An update on Android: the APK comes as every other download does, and Android's own installer puts it in after
//! asking. Android ends the app while it does that, and may already end it when the person allows the install.

#[cfg(test)]
#[path = "update_android_tests.rs"]
mod tests;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use gpui::*;
use serde::{Deserialize, Serialize};

use super::update::{Asset, Channel, Release, DOWNLOAD_URL};
use super::update_install::{self as install, Target};
use super::update_sig::{self, PublicKey};
use super::updater::{self, download_page, fetch, kept, main_window, may_leave, now_secs, set_phase, Phase, State};
use crate::i18n::{t, tr};
use crate::overlay::{self, Choice, Toast};
use crate::settings;

const PRODUCT: &str = "FundaCAD";
/// The update that waits while the person is in Android's settings, a [`Pending`].
const PENDING_KEY: &str = "updates.pending";
/// After this long in the settings the person is doing something else.
const PENDING_SECS: u64 = 15 * 60;
/// The download, Android's copy of it, and the app and the engine unpacked take this many times the APK's size.
const ROOM: u64 = 5;

/// What Android answers to an install.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
enum Answer {
    Installed,
    Declined,
    OtherKey,
    NoSpace,
    Older,
    Blocked,
    Unfit,
    Failed(String),
    NoAnswer,
}

type Later<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Android as an update sees it, so tests answer for it. All but `ask_allowed` may block, so they run off the UI thread.
trait Phone: Send + Sync {
    /// Free bytes where the app keeps its files, None when unknown.
    fn free(&self) -> Option<u64>;
    fn metered(&self) -> bool;
    /// The version code of the APK, whether it is this app with the same key, and its version. None for no APK.
    fn inspect(&self, apk: &Path) -> Option<(u64, bool, String)>;
    fn allowed(&self) -> bool;
    /// Opens the setting behind `allowed`. True when it is on as the person comes back.
    fn ask_allowed(&self) -> Later<bool>;
    fn install(&self, apk: &Path) -> Later<Answer>;
}

#[derive(Clone)]
struct Flow {
    phone: Arc<dyn Phone>,
    key: PublicKey,
    /// The version code of the app that runs.
    own: u64,
}

/// A download that was checked and not installed yet, so a second try does not load it again.
struct Ready(Release, PathBuf);

impl Global for Ready {}

#[derive(Serialize, Deserialize)]
struct Pending {
    version: String,
    channel: String,
    older: bool,
    url: String,
    signature: String,
    size: Option<u64>,
    code: Option<u64>,
    file: PathBuf,
    at: u64,
}

impl Pending {
    fn new(release: &Release, file: &Path) -> Option<Self> {
        let asset = release.asset.clone()?;
        Some(Pending {
            version: release.version.clone(),
            channel: release.channel.id().into(),
            older: release.downgrade,
            url: asset.url,
            signature: asset.signature,
            size: asset.size,
            code: asset.code,
            file: file.into(),
            at: now_secs(),
        })
    }

    /// What to go on with in an app with version code `own`, None once it is too late for that.
    fn read(self, own: u64, now: u64) -> Option<(Release, PathBuf)> {
        let fresh = now.checked_sub(self.at).is_some_and(|waited| waited <= PENDING_SECS);
        if !fresh || self.code.is_none_or(|code| code <= own) || !self.file.is_file() {
            return None;
        }
        let asset = Asset { url: self.url, signature: self.signature, size: self.size, code: self.code };
        let channel = Channel::parse(Some(&self.channel))?;
        Some((Release { version: self.version, channel, downgrade: self.older, asset: Some(asset) }, self.file))
    }
}

/// Downloads `release` and hands it to Android. Nothing else may be under way.
pub(super) fn start(release: Release, asset: Asset, own: u64, cx: &mut App) {
    match flow(own) {
        Some(flow) => run(flow, release, asset, cx),
        None => cx.open_url(DOWNLOAD_URL),
    }
}

fn flow(own: u64) -> Option<Flow> {
    #[cfg(test)]
    if let Some(flow) = tests::POSE.with_borrow(Clone::clone) {
        return Some(Flow { own, ..flow });
    }
    Some(Flow { phone: phone()?, key: update_sig::shipped(), own })
}

fn run(flow: Flow, release: Release, asset: Asset, cx: &mut App) {
    if let Some(Ready(_, file)) = cx.try_global::<Ready>().filter(|r| r.0 == release && r.1.is_file()) {
        let file = file.clone();
        set_phase(cx, Phase::Installing);
        cx.spawn(async move |cx| hand_over(flow, release, file, cx).await).detach();
        return;
    }
    forget_file(cx);
    set_phase(cx, Phase::Downloading(0, updater::NO_SIZE));
    cx.spawn(async move |cx| {
        let size = asset.size.unwrap_or_default();
        if !fits(&flow, size, cx).await {
            return;
        }
        let Some((file, ..)) = fetch(asset, release.version.clone(), cx).await else { return };
        cx.update(|cx| cx.set_global(Ready(release.clone(), file.clone())));
        hand_over(flow, release, file, cx).await;
    })
    .detach();
}

/// Whether a download of `size` bytes may start, which it says or asks itself.
async fn fits(flow: &Flow, size: u64, cx: &mut AsyncApp) -> bool {
    let phone = flow.phone.clone();
    let (free, metered) = cx.background_executor().spawn(async move { (phone.free(), phone.metered()) }).await;
    if free.is_some_and(|free| free < size * ROOM) {
        cx.update(|cx| {
            set_phase(cx, Phase::Idle);
            overlay::toast(cx, no_room(size));
        });
        return false;
    }
    let question = tr!("updates.meteredTitle", mb = megabytes(size));
    let load = Choice::primary(t("updates.download")).icon("import").hint(t("updates.meteredHint"));
    let go = !metered || ask(question, load, cx).await;
    if !go {
        cx.update(|cx| set_phase(cx, Phase::Idle));
    }
    go
}

fn megabytes(bytes: u64) -> i64 {
    bytes.div_ceil(1_000_000) as i64
}

fn no_room(size: u64) -> Toast {
    Toast::error(tr!("updates.noRoom", mb = megabytes(size * ROOM)))
}

/// Whether the person picks `yes`.
async fn ask(question: String, yes: Choice, cx: &mut AsyncApp) -> bool {
    let Some(mut cx) = main_window(cx) else { return false };
    let choices = vec![yes, Choice::plain(t("common.cancel"))];
    let Ok(answer) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else { return false };
    answer.recv().await.ok().flatten() == Some(0)
}

/// Checks the downloaded `file` again, gets the person's work safe and their permission, and has Android install it.
async fn hand_over(flow: Flow, release: Release, file: PathBuf, cx: &mut AsyncApp) {
    let Some(asset) = release.asset.clone() else { return };
    cx.update(|cx| set_phase(cx, Phase::Installing));
    let (f, apk, version) = (flow.clone(), file.clone(), release.version.clone());
    let refused = cx
        .background_executor()
        .spawn(async move {
            if let Err(e) = update_sig::verify_file(&f.key, &asset.signature, &install::expect(&asset, &version), &apk)
            {
                return Err(install::Fail::Unverified(e));
            }
            Ok(match f.phone.inspect(&apk) {
                None => Err(Answer::Failed("the file is no Android app".into())),
                Some((_, false, _)) => Err(Answer::OtherKey),
                Some((_, _, is)) if is.trim_start_matches('v') != version => {
                    Err(Answer::Failed(tr!("updates.wrongVersion", actual = is, version = version)))
                }
                Some((code, ..)) if code <= f.own => Err(Answer::Older),
                Some((code, ..)) if Some(code) != asset.code => {
                    Err(Answer::Failed(tr!("updates.wrongBuild", version = version)))
                }
                Some(_) => Ok(f.phone.allowed()),
            })
        })
        .await;
    let allowed = match refused {
        Ok(Ok(allowed)) => allowed,
        Ok(Err(answer)) => return cx.update(|cx| finish(&release, answer, cx)),
        Err(fail) => {
            return cx.update(|cx| {
                set_phase(cx, Phase::Idle);
                forget_file(cx);
                overlay::toast(cx, updater::fail_toast(&fail));
            })
        }
    };
    // Android may end the app as soon as its settings are open, so the work comes before them.
    if !may_leave(cx).await {
        cx.update(kept);
        return;
    }
    if !allowed {
        let asked = cx.update(|cx| updater::work(cx));
        if !get_allowed(&flow, &release, &file, cx).await {
            return;
        }
        if cx.update(|cx| updater::work(cx)) != asked && !may_leave(cx).await {
            cx.update(kept);
            return;
        }
    }
    cx.update(|cx| overlay::toast(cx, Toast::info(t("updates.installing"))));
    let (phone, apk) = (flow.phone.clone(), file);
    let answer = cx.background_executor().spawn(async move { phone.install(&apk).await }).await;
    log::info!("Android on the update to {}: {answer:?}", release.version);
    cx.update(|cx| finish(&release, answer, cx));
}

/// Sends the person to the setting that lets this app ask for installs, and says so when they come back without it.
async fn get_allowed(flow: &Flow, release: &Release, file: &Path, cx: &mut AsyncApp) -> bool {
    let open =
        Choice::primary(t("updates.allowOpen")).icon("settings").hint(tr!("updates.allowHint", product = PRODUCT));
    if !ask(tr!("updates.allowTitle", product = PRODUCT), open, cx).await {
        cx.update(kept);
        return false;
    }
    if let Some(pending) = Pending::new(release, file) {
        settings::write(PENDING_KEY, &pending);
    }
    let allowed = flow.phone.ask_allowed().await;
    settings::remove(&[PENDING_KEY]);
    if !allowed {
        cx.update(|cx| {
            set_phase(cx, Phase::Idle);
            overlay::toast(cx, again(Toast::warning(tr!("updates.notAllowed", product = PRODUCT)), release));
        });
    }
    allowed
}

fn again(toast: Toast, release: &Release) -> Toast {
    let release = release.clone();
    toast.with_action("sync", t("plugins.install"), move |_, cx| updater::start_install(release.clone(), cx))
}

/// Says what came of the install. A file that can never be installed goes, any other stays for the next try.
fn finish(release: &Release, answer: Answer, cx: &mut App) {
    set_phase(cx, Phase::Idle);
    let size = release.asset.as_ref().and_then(|a| a.size).unwrap_or_default();
    if matches!(answer, Answer::OtherKey | Answer::Older | Answer::Unfit | Answer::Failed(_)) {
        forget_file(cx);
    }
    if matches!(answer, Answer::Installed | Answer::Older) {
        cx.default_global::<State>().found = None;
    }
    let toast = match answer {
        Answer::Installed => Toast::info(tr!("updates.relaunchFailed", product = PRODUCT)),
        Answer::Declined => again(Toast::info(t("updates.declined")), release),
        Answer::NoAnswer => again(Toast::warning(t("updates.noAnswer")), release),
        Answer::NoSpace => no_room(size),
        Answer::Older => Toast::info(t("updates.notHigher")),
        Answer::OtherKey => download_page(Toast::error(tr!("updates.otherKey", product = PRODUCT))),
        Answer::Blocked => download_page(Toast::error(t("updates.blocked"))),
        Answer::Unfit => Toast::error(t("updates.unfit")),
        Answer::Failed(why) => {
            let why = if why.is_empty() { "Android gave no reason".into() } else { why };
            download_page(Toast::error(tr!("updates.installFailed", why = why)))
        }
    };
    overlay::toast(cx, toast);
}

/// Deletes the download that was kept for another try.
fn forget_file(cx: &mut App) {
    if !cx.has_global::<Ready>() {
        return;
    }
    let Ready(_, file) = cx.remove_global::<Ready>();
    if let Some(dir) = file.parent().filter(|d| d.starts_with(install::download_dir())) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Goes on with an update Android ended the app in, as it can when its setting for installs changes. Returns the file
/// that is still needed.
pub(super) fn go_on(cx: &mut App) -> Option<PathBuf> {
    let pending = settings::read::<Pending>(PENDING_KEY);
    if settings::is_set(PENDING_KEY) {
        settings::remove(&[PENDING_KEY]);
    }
    let Ok(Target::Android { code }) = install::detect() else { return None };
    let (release, file) = pending?.read(code, now_secs())?;
    go_on_with(flow(code)?, release, file.clone(), cx);
    Some(file)
}

fn go_on_with(flow: Flow, release: Release, file: PathBuf, cx: &mut App) {
    cx.set_global(Ready(release.clone(), file.clone()));
    cx.spawn(async move |cx| {
        // The question about the recovered work comes first, and the check at the start ends by itself.
        loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let resume = cx.update(|cx| {
                let phase = cx.default_global::<State>().phase.clone();
                if overlay::question_up(cx) || phase == Phase::Checking {
                    return None;
                }
                let resume = phase == Phase::Idle && updater::channel(cx) == release.channel;
                if resume {
                    set_phase(cx, Phase::Installing);
                }
                Some(resume)
            });
            match resume {
                None => continue,
                Some(true) => break,
                Some(false) => return,
            }
        }
        let phone = flow.phone.clone();
        if cx.background_executor().spawn(async move { phone.allowed() }).await {
            hand_over(flow, release, file, cx).await;
        } else {
            cx.update(|cx| set_phase(cx, Phase::Idle));
        }
    })
    .detach();
}

#[cfg(not(target_os = "android"))]
fn phone() -> Option<Arc<dyn Phone>> {
    None
}

#[cfg(target_os = "android")]
fn phone() -> Option<Arc<dyn Phone>> {
    Some(Arc::new(here::Here))
}

#[cfg(target_os = "android")]
mod here {
    use std::path::Path;

    use gpui_android::installer::{self, Answer as Said};

    use super::{Answer, Later, Phone};

    pub struct Here;

    impl Phone for Here {
        fn free(&self) -> Option<u64> {
            use std::os::unix::ffi::OsStrExt as _;
            let dir = std::ffi::CString::new(crate::settings::config_dir()?.as_os_str().as_bytes()).ok()?;
            // SAFETY: `dir` ends in a zero, and the call only fills `stat`, for which all zeros is a value.
            unsafe {
                let mut stat: libc::statvfs = std::mem::zeroed();
                (libc::statvfs(dir.as_ptr(), &mut stat) == 0).then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
            }
        }

        fn metered(&self) -> bool {
            installer::metered()
        }

        fn inspect(&self, apk: &Path) -> Option<(u64, bool, String)> {
            installer::inspect(apk)
        }

        fn allowed(&self) -> bool {
            installer::allowed()
        }

        fn ask_allowed(&self) -> Later<bool> {
            let said = installer::ask_allowed();
            Box::pin(async move { said.await == Ok(Said::Allowed) })
        }

        fn install(&self, apk: &Path) -> Later<Answer> {
            let said = installer::install(apk);
            Box::pin(async move {
                match said.await {
                    Ok(Said::Installed) => Answer::Installed,
                    Ok(Said::Declined) => Answer::Declined,
                    Ok(Said::OtherKey) => Answer::OtherKey,
                    Ok(Said::NoSpace) => Answer::NoSpace,
                    Ok(Said::Older) => Answer::Older,
                    Ok(Said::Blocked) => Answer::Blocked,
                    Ok(Said::Unfit) => Answer::Unfit,
                    Ok(Said::Failed(why)) => Answer::Failed(why),
                    Ok(Said::NotAllowed | Said::Allowed | Said::NoAnswer) | Err(_) => Answer::NoAnswer,
                }
            })
        }
    }
}
