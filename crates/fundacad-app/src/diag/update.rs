//! The update check, FundaCAD 1's updates.ts, updatePrefs.ts and update_channel.rs: the picked channel's latest.json,
//! in FundaCAD 1's format, read off the UI thread through [`Net`] so tests serve a fake feed. A release newer than this
//! build is offered, and an older one only when the channel picked is not the one this build came from.

#[cfg(test)]
#[path = "update_tests.rs"]
pub(crate) mod tests;

use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::i18n::tr;

pub const DOWNLOAD_URL: &str = "https://fundacad.dev/download/";
/// FundaCAD 1's fundacad.updates.auto, false turns the automatic check off.
pub const SETTING: &str = "updates.auto";
pub const PERIOD_KEY: &str = "updates.period";
pub const CHANNEL_KEY: &str = "updates.channel";
/// Unix seconds of the last automatic check that reached the feed.
pub const LAST_KEY: &str = "updates.lastCheck";
/// A local latest.json read in place of the feed, for tests and screenshots, honoured by debug builds only. Its
/// download urls may be paths relative to the file.
pub const FEED_ENV: &str = "FUNDA_UPDATE_FEED";

const MAX_FEED: u64 = 1 << 20;
const MAX_DOWNLOAD: u64 = 2 << 30;
/// A download that has not finished by then is given up, so a slow connection cannot hold the updater forever.
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(30 * 60);
/// A connection that sends nothing for this long is given up.
const STALL: Duration = Duration::from_secs(30);
/// A failed automatic check tries again after this long.
pub const RETRY_SECS: u64 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Rc,
    Develop,
}

impl Channel {
    pub const ALL: [Channel; 3] = [Channel::Stable, Channel::Rc, Channel::Develop];

    pub fn id(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Rc => "rc",
            Channel::Develop => "develop",
        }
    }

    pub fn parse(id: Option<&str>) -> Option<Channel> {
        Self::ALL.into_iter().find(|c| Some(c.id()) == id)
    }

    /// Note: the stable feed is also FundaCAD 1's, whose platform keys FundaCAD 2 never asks for, so it cannot pick
    /// up a FundaCAD 1 installer. `v2-rc` holds only the feed and the plugin list, its files are on each version's tag.
    pub fn feed(self) -> &'static str {
        match self {
            Channel::Stable => "https://github.com/Paraxdev/fundacad/releases/latest/download/latest.json",
            Channel::Rc => "https://github.com/Paraxdev/fundacad/releases/download/v2-rc/latest.json",
            Channel::Develop => "https://github.com/Paraxdev/fundacad/releases/download/v2-experimental/latest.json",
        }
    }

    /// 2.0.0 came from Stable, 2.0.0-rc.1 from Release Candidate, any other suffix from Develop.
    pub fn of_version(v: &str) -> Channel {
        match parse(v) {
            Some(v) if v.pre.is_empty() => Channel::Stable,
            Some(v) if v.pre[0] == "rc" => Channel::Rc,
            _ => Channel::Develop,
        }
    }

    /// Whether a build of version `v` can have come over this channel. Release Candidate ends in the finished version.
    fn gives(self, v: &str) -> bool {
        let from = Channel::of_version(v);
        from == self || (self == Channel::Rc && from == Channel::Stable)
    }

    pub fn icon(self) -> &'static str {
        match self {
            Channel::Stable => "check",
            Channel::Rc => "search",
            Channel::Develop => "bug",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Channel::Stable => "prefs.updates.channel.stable",
            Channel::Rc => "prefs.updates.channel.rc",
            Channel::Develop => "prefs.updates.channel.develop",
        }
    }
}

/// The picked channel, else the one this build came from.
pub fn picked(stored: Option<&str>, current: &str) -> Channel {
    Channel::parse(stored).unwrap_or_else(|| Channel::of_version(current))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Launch,
    Daily,
    Weekly,
}

impl Period {
    pub const ALL: [Period; 3] = [Period::Launch, Period::Daily, Period::Weekly];

    pub fn id(self) -> &'static str {
        match self {
            Period::Launch => "launch",
            Period::Daily => "daily",
            Period::Weekly => "weekly",
        }
    }

    pub fn parse(id: Option<&str>) -> Period {
        Self::ALL.into_iter().find(|p| Some(p.id()) == id).unwrap_or(Period::Daily)
    }

    fn secs(self) -> u64 {
        match self {
            Period::Launch => 0,
            Period::Daily => 24 * 3600,
            Period::Weekly => 7 * 24 * 3600,
        }
    }
}

/// When the next automatic check is due, unix seconds, None for not this session. `reached` is true once a check of
/// this session got an answer from the feed, `failed_at` the time of this session's last failed one.
pub fn next_due(period: Period, last: Option<u64>, failed_at: Option<u64>, reached: bool, now: u64) -> Option<u64> {
    let retry = failed_at.filter(|f| *f <= now).map_or(0, |f| f + RETRY_SECS);
    if period == Period::Launch {
        return (!reached).then_some(retry);
    }
    // A last check in the future is a clock that moved back, so it does not hold the next one off.
    let next = last.filter(|l| *l <= now).map_or(0, |l| l + period.secs());
    Some(next.max(retry))
}

#[derive(Debug, PartialEq, Eq)]
struct Version<'a> {
    core: [u64; 3],
    pre: Vec<&'a str>,
}

fn parse(v: &str) -> Option<Version<'_>> {
    let v = v.trim().trim_start_matches('v');
    let v = v.split('+').next()?;
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let mut nums = core.split('.').map(|n| n.parse::<u64>().ok());
    let core = [nums.next()??, nums.next()??, nums.next()??];
    if nums.next().is_some() {
        return None;
    }
    let pre = pre.map_or_else(Vec::new, |p| p.split('.').collect());
    if pre.iter().any(|p| p.is_empty()) {
        return None;
    }
    Some(Version { core, pre })
}

fn cmp_ident(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        _ => a.cmp(b),
    }
}

/// Semver precedence, None when either is not a version.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse(a)?, parse(b)?);
    let by_core = a.core.cmp(&b.core);
    if by_core != Ordering::Equal {
        return Some(by_core);
    }
    Some(match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => {
            for (x, y) in a.pre.iter().zip(&b.pre) {
                let o = cmp_ident(x, y);
                if o != Ordering::Equal {
                    return Some(o);
                }
            }
            a.pre.len().cmp(&b.pre.len())
        }
    })
}

/// FundaCAD 1's releases can be the Latest one of this repository too, and its versions are no channel of a later app.
fn from_fundacad_1(version: &str, current: &str) -> bool {
    matches!((parse(version), parse(current)), (Some(v), Some(c)) if v.core[0] < 2 && c.core[0] >= 2)
}

/// The file of a release for this install, as latest.json's `platforms` entry names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    /// Base64 of the minisign `.sig` file, see update_sig.
    pub signature: String,
    /// Bytes, which only the Android entry says.
    pub size: Option<u64>,
    /// The number Android compares, it takes only a higher one over the installed one.
    pub code: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub channel: Channel,
    /// Older than this build, offered because the picked channel is not the build's.
    pub downgrade: bool,
    /// None when this install cannot update itself or the release has no file for it.
    pub asset: Option<Asset>,
}

impl Release {
    pub fn channel_label(&self) -> String {
        crate::i18n::t(self.channel.label_key())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Newer(Release),
    UpToDate,
    NoRelease(Channel),
    /// The release came without an app for Android.
    NoApk(String),
    /// Built before this app, which Android never goes back to.
    Behind(Channel, String),
    Offline(String),
    Failed(String),
}

impl Outcome {
    pub fn message(&self, current: &str) -> String {
        match self {
            Outcome::Newer(r) if r.downgrade => {
                tr!("updates.olderAvailable", channel = r.channel_label(), version = r.version.as_str())
            }
            Outcome::Newer(r) => tr!("updates.newer", version = r.version.as_str(), current = current),
            Outcome::UpToDate => tr!("updates.latest", current = current),
            Outcome::NoRelease(channel) => crate::i18n::t(match channel {
                Channel::Stable => "prefs.updates.channel.noStable",
                Channel::Rc => "prefs.updates.channel.noRc",
                Channel::Develop => "updates.noRelease",
            }),
            Outcome::NoApk(version) => tr!("updates.noApk", version = version.as_str()),
            Outcome::Behind(channel, version) => {
                tr!("updates.behind", channel = crate::i18n::t(channel.label_key()), version = version.as_str())
            }
            Outcome::Offline(why) => tr!("updates.offline", why = why),
            Outcome::Failed(why) => tr!("updates.checkFailedWhy", why = why),
        }
    }

    /// Whether the feed answered, which is what an automatic check records.
    pub fn reached(&self) -> bool {
        !matches!(self, Outcome::Offline(_) | Outcome::Failed(_))
    }

    /// What is left of this on Android for an app with version code `own`.
    pub fn on_android(self, own: u64) -> Outcome {
        let Outcome::Newer(r) = self else { return self };
        match r.asset.as_ref().and_then(|a| a.code.zip(a.size)) {
            None => Outcome::NoApk(r.version),
            Some((code, _)) if code <= own => Outcome::Behind(r.channel, r.version),
            Some(_) => Outcome::Newer(r),
        }
    }
}

/// What a fetch of `channel`'s feed means. `status` is None when no answer came back. `platform` is this install's
/// key in `platforms`, None when it does not update itself.
pub fn judge(
    current: &str,
    channel: Channel,
    platform: Option<&str>,
    status: Option<u16>,
    body: &str,
    transport: &str,
) -> Outcome {
    match status {
        None => Outcome::Offline(if transport.is_empty() { "no answer".into() } else { transport.to_string() }),
        Some(404) => Outcome::NoRelease(channel),
        Some(200) => {
            let json = serde_json::from_str::<serde_json::Value>(body).ok();
            let Some(version) = json.as_ref().and_then(|j| j.get("version")?.as_str()) else {
                return Outcome::Failed("the release has no readable latest.json".into());
            };
            let order = compare(version, current);
            let not_yet = channel != Channel::Develop && !channel.gives(version)
                || channel == Channel::Stable && from_fundacad_1(version, current);
            if order.is_some() && not_yet {
                return Outcome::NoRelease(channel);
            }
            let may_go_back = !channel.gives(current);
            let downgrade = match order {
                Some(Ordering::Greater) => false,
                Some(Ordering::Less) if may_go_back => true,
                Some(_) => return Outcome::UpToDate,
                None => return Outcome::Failed(format!("{version} is not a version")),
            };
            let asset = platform.and_then(|key| {
                let entry = json.as_ref()?.get("platforms")?.get(key)?;
                let field = |k: &str| entry.get(k)?.as_str().filter(|s| !s.trim().is_empty()).map(str::to_string);
                let number = |k: &str| entry.get(k)?.as_u64();
                Some(Asset {
                    url: field("url")?,
                    signature: field("signature")?,
                    size: number("size"),
                    code: number("version_code"),
                })
            });
            // Going back is only worth offering when it can be installed here. Android says what the release lacks.
            let android = platform.is_some_and(|key| key.starts_with("fc2-android-"));
            if downgrade && asset.is_none() && !android {
                return Outcome::UpToDate;
            }
            let version = version.trim_start_matches('v').to_string();
            Outcome::Newer(Release { version, channel, downgrade, asset })
        }
        Some(code) => Outcome::Failed(format!("GitHub answered {code}")),
    }
}

pub struct Fetched {
    pub status: Option<u16>,
    pub body: String,
    pub error: String,
}

/// The network as the updater sees it, so tests answer from memory. Every call blocks, so it runs off the UI thread.
pub trait Net: Send + Sync {
    fn get(&self, url: &str) -> Fetched;
    /// Writes `url` to `to`, calling `progress` with the bytes so far and the whole size when known.
    fn download(&self, url: &str, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String>;
}

pub fn copy_to(
    r: &mut dyn Read,
    to: &Path,
    total: Option<u64>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), String> {
    let mut out = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > MAX_DOWNLOAD {
            return Err("the download is too large".into());
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        progress(got, total);
    }
    out.sync_all().map_err(|e| e.to_string())?;
    match total {
        Some(t) if t != got => Err(format!("the download stopped at {got} of {t} bytes")),
        _ => Ok(()),
    }
}

pub struct Web;

impl Web {
    fn agent(whole: Duration, stall: Duration) -> ureq::Agent {
        ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(whole))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_per_read(Some(stall))
            .build()
            .into()
    }
}

impl Net for Web {
    fn get(&self, url: &str) -> Fetched {
        let fail = |status, error: String| Fetched { status, body: String::new(), error };
        match Self::agent(Duration::from_secs(60), STALL).get(url).header("Accept", "application/json").call() {
            Err(ureq::Error::StatusCode(code)) => fail(Some(code), String::new()),
            Err(e) => fail(None, e.to_string()),
            Ok(resp) => {
                let mut body = String::new();
                match resp.into_body().into_reader().take(MAX_FEED).read_to_string(&mut body) {
                    Ok(_) => Fetched { status: Some(200), body, error: String::new() },
                    Err(e) => fail(None, e.to_string()),
                }
            }
        }
    }

    fn download(&self, url: &str, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
        if !url.starts_with("https://") {
            return Err(format!("{url} is not an https address"));
        }
        let resp = Self::agent(DOWNLOAD_LIMIT, STALL).get(url).call().map_err(|e| match e {
            ureq::Error::StatusCode(code) => format!("the server answered {code}"),
            other => other.to_string(),
        })?;
        let total = resp.body().content_length();
        copy_to(&mut resp.into_body().into_reader(), to, total, progress)
    }
}

/// [`FEED_ENV`]: one latest.json for every channel, its files read from disk.
pub struct LocalFeed(pub PathBuf);

impl Net for LocalFeed {
    fn get(&self, _url: &str) -> Fetched {
        match std::fs::read_to_string(&self.0) {
            Ok(body) => Fetched { status: Some(200), body, error: String::new() },
            Err(_) => Fetched { status: Some(404), body: String::new(), error: String::new() },
        }
    }

    fn download(&self, url: &str, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
        let from = self.0.parent().unwrap_or(Path::new(".")).join(url.trim_start_matches("file://"));
        let mut f = std::fs::File::open(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        let total = f.metadata().ok().map(|m| m.len());
        copy_to(&mut f, to, total, progress)
    }
}

pub fn net() -> Box<dyn Net> {
    match local_feed() {
        Some(path) => Box::new(LocalFeed(path)),
        None => Box::new(Web),
    }
}

/// [`FEED_ENV`], which a release build ignores so nobody can point it at another feed.
pub fn local_feed() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| std::env::var_os(FEED_ENV)).flatten().map(PathBuf::from)
}

/// Blocks, so it runs on a background thread.
pub fn check(net: &dyn Net, current: &str, channel: Channel, platform: Option<&str>) -> Outcome {
    let got = net.get(channel.feed());
    judge(current, channel, platform, got.status, &got.body, &got.error)
}
