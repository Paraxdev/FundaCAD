use std::cmp::Ordering::*;
use std::collections::HashMap;
use std::sync::Mutex;

use super::*;

#[test]
fn versions_compare_by_semver() {
    assert_eq!(compare("2.0.1", "2.0.0"), Some(Greater));
    assert_eq!(compare("v2.0.0", "2.0.0"), Some(Equal));
    assert_eq!(compare("2.0.0", "2.0.0-indev.0"), Some(Greater));
    assert_eq!(compare("2.0.0-indev.1", "2.0.0-indev.0"), Some(Greater));
    assert_eq!(compare("2.0.0-indev.10", "2.0.0-indev.9"), Some(Greater));
    assert_eq!(compare("2.0.0-beta", "2.0.0-alpha.9"), Some(Greater));
    assert_eq!(compare("2.0.0-alpha.10", "2.0.0-alpha.9"), Some(Greater));
    assert_eq!(compare("2.0.0-alpha", "2.0.0-alpha.1"), Some(Less));
    assert_eq!(compare("2.0.0-1", "2.0.0-alpha"), Some(Less));
    assert_eq!(compare("1.9.12", "2.0.0-indev.0"), Some(Less));
    assert_eq!(compare("10.0.0", "9.9.9"), Some(Greater));
    assert_eq!(compare("2.0.0+build.5", "2.0.0"), Some(Equal));
    assert_eq!(compare("2.0", "2.0.0"), None);
    assert_eq!(compare("latest", "2.0.0"), None);
}

const KEY: &str = "fc2-windows-x86_64-setup";

fn feed(version: &str) -> String {
    format!(
        r#"{{"version":"{version}","platforms":{{
            "windows-x86_64":{{"url":"https://x/fc1-setup.exe","signature":"c2ln"}},
            "{KEY}":{{"url":"https://x/fc2-setup.exe","signature":"c2ln"}}}}}}"#
    )
}

fn newer(version: &str, channel: Channel, downgrade: bool, asset: bool) -> Outcome {
    let asset =
        asset.then(|| Asset { url: "https://x/fc2-setup.exe".into(), signature: "c2ln".into(), ..Asset::default() });
    Outcome::Newer(Release { version: version.into(), channel, downgrade, asset })
}

#[test]
fn the_feed_is_judged_honestly() {
    let now = "2.0.0-indev.0";
    let dev = Channel::Develop;
    let judge = |status, body: &str, err: &str| judge(now, dev, Some(KEY), status, body, err);
    assert_eq!(judge(Some(200), &feed("2.0.1"), ""), newer("2.0.1", dev, false, true));
    assert_eq!(judge(Some(200), &feed("v2.1.0"), ""), newer("2.1.0", dev, false, true));
    assert_eq!(judge(Some(200), &feed("1.4.0"), ""), Outcome::UpToDate);
    assert_eq!(judge(Some(404), "Not Found", ""), Outcome::NoRelease(dev));
    assert_eq!(judge(None, "", "Could not resolve host"), Outcome::Offline("Could not resolve host".into()));
    assert!(matches!(judge(Some(200), "<html>", ""), Outcome::Failed(_)));
    assert!(matches!(judge(Some(500), "", ""), Outcome::Failed(_)));
}

#[test]
fn only_this_installs_own_file_is_taken() {
    let now = "2.0.0-indev.0";
    let fc1_only = r#"{"version":"2.0.1","platforms":{"windows-x86_64":{"url":"u","signature":"s"}}}"#;
    let got = judge(now, Channel::Develop, Some(KEY), Some(200), fc1_only, "");
    assert_eq!(got, newer("2.0.1", Channel::Develop, false, false));
    let got = judge(now, Channel::Develop, None, Some(200), &feed("2.0.1"), "");
    assert_eq!(got, newer("2.0.1", Channel::Develop, false, false));
    let unsigned = format!(r#"{{"version":"2.0.1","platforms":{{"{KEY}":{{"url":"u","signature":""}}}}}}"#);
    let got = judge(now, Channel::Develop, Some(KEY), Some(200), &unsigned, "");
    assert_eq!(got, newer("2.0.1", Channel::Develop, false, false));
}

#[test]
fn android_is_offered_only_an_apk_it_takes() {
    let key = "fc2-android-aarch64-apk";
    let feed = |version: &str, entry: &str| format!(r#"{{"version":"{version}","platforms":{{"{key}":{entry}}}}}"#);
    let judge =
        |channel, body: &str| judge("2.1.0-indev.4", channel, Some(key), Some(200), body, "").on_android(100_300);
    let apk = |code: u64| format!(r#"{{"url":"https://x/a.apk","signature":"c2ln","version_code":{code},"size":5}}"#);

    let got = judge(Channel::Develop, &feed("2.1.0-indev.5", &apk(100_301)));
    let Outcome::Newer(r) = &got else { panic!("{got:?}") };
    assert_eq!(r.asset.as_ref().map(|a| (a.code, a.size)), Some((Some(100_301), Some(5))));

    // The feed of a release whose APK did not build, and one from before the feed said the code.
    for entry in ["{}", r#"{"url":"https://x/a.apk","signature":"c2ln"}"#] {
        let got = judge(Channel::Develop, &feed("2.1.0-indev.5", entry));
        assert_eq!(got, Outcome::NoApk("2.1.0-indev.5".into()));
        assert!(got.reached() && got.message("").contains("without an app for Android"), "{}", got.message(""));
    }

    // Going back to a release without an app for Android is no news that this build is the latest.
    assert_eq!(judge(Channel::Stable, &feed("2.0.0", "{}")), Outcome::NoApk("2.0.0".into()));

    // Another channel can name an older version, which installs only when it was built later.
    assert!(matches!(judge(Channel::Stable, &feed("2.0.0", &apk(100_301))), Outcome::Newer(r) if r.downgrade));
    for code in [100_300, 100_299] {
        let got = judge(Channel::Stable, &feed("2.0.0", &apk(code)));
        assert_eq!(got, Outcome::Behind(Channel::Stable, "2.0.0".into()));
        assert!(got.reached());
    }
}

#[test]
fn an_older_version_is_offered_only_from_the_other_channel() {
    let dev_build = "2.1.0-indev.4";
    let got = judge(dev_build, Channel::Stable, Some(KEY), Some(200), &feed("2.0.0"), "");
    assert_eq!(got, newer("2.0.0", Channel::Stable, true, true));
    let got = judge(dev_build, Channel::Develop, Some(KEY), Some(200), &feed("2.1.0-indev.3"), "");
    assert_eq!(got, Outcome::UpToDate);
}

#[test]
fn a_fundacad_1_feed_on_stable_means_no_stable_release_yet() {
    let fc1 = r#"{"version":"1.0.740","platforms":{"windows-x86_64":{"url":"u","signature":"s"}}}"#;
    for current in ["2.0.0-rc.1", "2.1.0-indev.4", "2.0.0", "3.0.0"] {
        let got = judge(current, Channel::Stable, Some(KEY), Some(200), fc1, "");
        assert_eq!(got, Outcome::NoRelease(Channel::Stable), "{current}");
        assert_eq!(got.message(current), "No stable release yet");
    }
    let got = judge("2.0.0", Channel::Stable, Some(KEY), Some(200), &feed("2.0.0"), "");
    assert_eq!(got, Outcome::UpToDate);
    let got = judge("3.0.0", Channel::Stable, Some(KEY), Some(200), &feed("2.9.0"), "");
    assert_eq!(got, Outcome::UpToDate);
    let got = judge("1.0.739", Channel::Stable, Some(KEY), Some(200), fc1, "");
    assert!(matches!(got, Outcome::Newer(_)), "{got:?}");
}

#[test]
fn the_build_says_its_channel_until_one_is_picked() {
    assert_eq!(Channel::of_version("2.0.0-indev.0"), Channel::Develop);
    assert_eq!(Channel::of_version("2.0.0"), Channel::Stable);
    assert_eq!(picked(None, "2.0.0"), Channel::Stable);
    assert_eq!(picked(Some("develop"), "2.0.0"), Channel::Develop);
    assert_eq!(picked(Some("nightly"), "2.0.0-indev.0"), Channel::Develop);
    for (version, from) in [
        ("2.0.0-rc.1", Channel::Rc),
        ("v2.1.0-rc.12+build.3", Channel::Rc),
        ("2.0.0+rc.1", Channel::Stable),
        ("2.0.0-rcx.1", Channel::Develop),
        ("2.0.0-indev.rc", Channel::Develop),
        ("2.0.0-beta.1", Channel::Develop),
        ("rc", Channel::Develop),
    ] {
        assert_eq!(Channel::of_version(version), from, "{version}");
        assert_eq!(picked(None, version), from, "{version}");
    }
    assert_eq!(picked(Some("rc"), "2.0.0"), Channel::Rc);
    let feeds = Channel::ALL.map(Channel::feed);
    assert_eq!(
        feeds.map(|f| f.trim_start_matches("https://github.com/Paraxdev/fundacad/releases/")),
        ["latest/download/latest.json", "download/v2-rc/latest.json", "download/v2-experimental/latest.json"]
    );
}

#[test]
fn checks_come_due_once_per_period() {
    let day = 24 * 3600;
    let now = 100 * day;
    assert_eq!(Period::parse(Some("weekly")), Period::Weekly);
    assert_eq!(Period::parse(Some("hourly")), Period::Daily);
    assert_eq!(next_due(Period::Daily, None, None, false, now), Some(0));
    assert_eq!(next_due(Period::Daily, Some(now - 3600), None, true, now), Some(now - 3600 + day));
    assert_eq!(next_due(Period::Weekly, Some(now - day), None, false, now), Some(now + 6 * day));
    // A clock moved back does not stop the checks.
    assert_eq!(next_due(Period::Daily, Some(now + 5 * day), None, false, now), Some(0));
    assert_eq!(next_due(Period::Launch, Some(now - 60), None, false, now), Some(0));
    assert_eq!(next_due(Period::Launch, Some(now - 60), None, true, now), None);
}

#[test]
fn a_failed_check_waits_an_hour() {
    let now = 1_000_000;
    assert_eq!(next_due(Period::Daily, None, Some(now - 60), false, now), Some(now - 60 + RETRY_SECS));
    assert_eq!(next_due(Period::Launch, None, Some(now), false, now), Some(now + RETRY_SECS));
}

#[test]
fn a_newer_version_names_both() {
    let r = Release { version: "2.0.1".into(), channel: Channel::Stable, downgrade: false, asset: None };
    assert_eq!(Outcome::Newer(r).message("2.0.0"), "FundaCAD 2.0.1 is out, this is 2.0.0");
    assert!(Outcome::NoRelease(Channel::Rc).reached());
    assert!(!Outcome::Offline("x".into()).reached());
}

/// A feed served from memory, the urls it was asked for kept.
#[derive(Default)]
pub(crate) struct FakeNet {
    pub pages: HashMap<String, (Option<u16>, String)>,
    pub files: HashMap<String, Vec<u8>>,
    pub asked: Mutex<Vec<String>>,
}

impl Net for FakeNet {
    fn get(&self, url: &str) -> Fetched {
        self.asked.lock().unwrap().push(url.to_string());
        match self.pages.get(url) {
            Some((status, body)) => Fetched { status: *status, body: body.clone(), error: "offline".into() },
            None => Fetched { status: Some(404), body: String::new(), error: String::new() },
        }
    }

    fn download(&self, url: &str, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
        self.asked.lock().unwrap().push(url.to_string());
        let bytes = self.files.get(url).ok_or("the server answered 404")?;
        copy_to(&mut bytes.as_slice(), to, Some(bytes.len() as u64), progress)
    }
}

#[test]
fn a_check_reads_the_picked_channels_feed() {
    let mut net = FakeNet::default();
    net.pages.insert(Channel::Develop.feed().into(), (Some(200), feed("2.0.0-indev.9")));
    let got = check(&net, "2.0.0-indev.1", Channel::Develop, Some(KEY));
    assert_eq!(got, newer("2.0.0-indev.9", Channel::Develop, false, true));
    assert_eq!(check(&net, "2.0.0-indev.1", Channel::Stable, Some(KEY)), Outcome::NoRelease(Channel::Stable));
    assert_eq!(*net.asked.lock().unwrap(), [Channel::Develop.feed(), Channel::Stable.feed()]);
}

fn feeds(stable: Option<&str>, rc: Option<&str>, develop: Option<&str>) -> FakeNet {
    let mut net = FakeNet::default();
    for (channel, version) in Channel::ALL.into_iter().zip([stable, rc, develop]) {
        if let Some(v) = version {
            net.pages.insert(channel.feed().into(), (Some(200), feed(v)));
        }
    }
    net
}

#[test]
fn each_channel_offers_its_own_versions() {
    use Channel::*;
    let offered = |net: &FakeNet, now: &str, on: Channel| check(net, now, on, Some(KEY));
    assert_eq!(compare("2.0.0-rc.1", "2.0.0-indev.900"), Some(Greater));
    assert_eq!(compare("2.0.0-rc.10", "2.0.0-rc.9"), Some(Greater));

    let testing = feeds(None, Some("2.0.0-rc.2"), Some("2.1.0-indev.301"));
    assert_eq!(offered(&testing, "2.0.0-indev.300", Rc), newer("2.0.0-rc.2", Rc, false, true));
    assert_eq!(offered(&testing, "2.0.0-indev.300", Develop), newer("2.1.0-indev.301", Develop, false, true));
    assert_eq!(offered(&testing, "2.0.0-rc.1", Rc), newer("2.0.0-rc.2", Rc, false, true));
    assert_eq!(offered(&testing, "2.0.0-rc.2", Rc), Outcome::UpToDate);
    assert_eq!(offered(&testing, "2.0.0-rc.2", Stable), Outcome::NoRelease(Stable));

    let out = feeds(Some("2.0.0"), Some("2.0.0"), Some("2.1.0-indev.310"));
    assert_eq!(offered(&out, "2.0.0-rc.2", Rc), newer("2.0.0", Rc, false, true));
    assert_eq!(offered(&out, "2.0.0-rc.2", Stable), newer("2.0.0", Stable, false, true));
    assert_eq!(offered(&out, "2.0.0", Rc), Outcome::UpToDate);
    assert_eq!(offered(&out, "2.0.0", Stable), Outcome::UpToDate);
    assert_eq!(offered(&out, "2.1.0-indev.301", Develop), newer("2.1.0-indev.310", Develop, false, true));
    assert_eq!(offered(&out, "2.1.0-indev.310", Develop), Outcome::UpToDate);
    assert_eq!(offered(&out, "2.1.0-indev.310", Stable), newer("2.0.0", Stable, true, true));
    assert_eq!(offered(&out, "2.1.0-indev.310", Rc), newer("2.0.0", Rc, true, true));

    let next = feeds(Some("2.0.1"), Some("2.1.0-rc.1"), Some("2.2.0-indev.400"));
    assert_eq!(offered(&next, "2.0.0", Stable), newer("2.0.1", Stable, false, true));
    assert_eq!(offered(&next, "2.0.0", Rc), newer("2.1.0-rc.1", Rc, false, true));
    assert_eq!(offered(&next, "2.1.0-rc.1", Stable), newer("2.0.1", Stable, true, true));
}

#[test]
fn a_finished_version_is_not_taken_back_to_an_older_candidate() {
    let net = feeds(Some("2.0.0"), Some("2.0.0-rc.3"), None);
    assert_eq!(check(&net, "2.0.0", Channel::Rc, Some(KEY)), Outcome::UpToDate);
    assert_eq!(check(&net, "2.0.0-rc.3", Channel::Rc, Some(KEY)), Outcome::UpToDate);
}

#[test]
fn a_feed_never_offers_what_its_channel_does_not_give() {
    let net = feeds(Some("2.1.0-rc.1"), Some("2.1.0-indev.5"), None);
    assert_eq!(check(&net, "2.0.0", Channel::Stable, Some(KEY)), Outcome::NoRelease(Channel::Stable));
    assert_eq!(check(&net, "2.0.0-rc.1", Channel::Rc, Some(KEY)), Outcome::NoRelease(Channel::Rc));
    let junk = feeds(Some("soon"), None, None);
    assert!(matches!(check(&junk, "2.0.0", Channel::Stable, Some(KEY)), Outcome::Failed(_)));
}

#[test]
fn an_empty_feed_says_which_release_is_not_there_yet() {
    let net = FakeNet::default();
    let said = Channel::ALL.map(|c| check(&net, "2.0.0-rc.1", c, Some(KEY)).message("2.0.0-rc.1"));
    assert_eq!(
        said,
        ["No stable release yet", "No release candidate yet", "There is no FundaCAD release to check against yet"]
    );
}

#[test]
fn a_local_feed_reads_files_beside_it() {
    let dir = std::env::temp_dir().join(format!("fc2-update-feed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("latest.json"), feed("9.0.0")).unwrap();
    std::fs::write(dir.join("setup.exe"), b"payload").unwrap();
    let net = LocalFeed(dir.join("latest.json"));
    assert_eq!(net.get("ignored").status, Some(200));
    let to = dir.join("copy.bin");
    let mut seen = Vec::new();
    net.download("setup.exe", &to, &mut |n, of| seen.push((n, of))).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"payload");
    assert_eq!(seen.last(), Some(&(7, Some(7))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_download_that_stands_still_ends_long_before_its_time_is_up() {
    use std::io::{Read as _, Write as _};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a.apk", server.local_addr().unwrap());
    let (done, held) = std::sync::mpsc::channel::<()>();
    let serve = std::thread::spawn(move || {
        let (mut to, _) = server.accept().unwrap();
        let _ = to.read(&mut [0; 4096]);
        to.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nthe first bytes").unwrap();
        let _ = held.recv();
    });
    let began = std::time::Instant::now();
    let agent = Web::agent(Duration::from_secs(20), Duration::from_millis(300));
    let resp = agent.get(&url).config().https_only(false).build().call().unwrap();
    let to = std::env::temp_dir().join(format!("fundacad-stalled-{}", std::process::id()));
    let mut got = 0;
    let end = copy_to(&mut resp.into_body().into_reader(), &to, Some(1000), &mut |n, _| got = n);
    drop(done);
    serve.join().unwrap();
    let _ = std::fs::remove_file(&to);
    assert!(end.is_err() && got == 15, "{end:?} after {got} bytes");
    assert!(began.elapsed() < Duration::from_secs(10), "it took {:?}", began.elapsed());
}
