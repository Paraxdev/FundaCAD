//! The way a card traces against a fake one, which makes no device.

use std::path::{Path, PathBuf};

use super::ways::{avoids_rays, Bad, Card, Failed, Verdict, Ways};

struct Fake {
    rays: bool,
    driver: &'static str,
    rays_draw: Result<(), Bad>,
    bvh_draws: Result<(), Bad>,
}

impl Card for Fake {
    fn uses_rays(&self) -> bool {
        self.rays
    }

    fn key(&self) -> String {
        format!("card {}", self.driver)
    }
}

fn check(t: &mut Fake) -> Result<(), Bad> {
    if t.rays {
        t.rays_draw.clone()
    } else {
        t.bvh_draws.clone()
    }
}

fn wrong() -> Result<(), Bad> {
    Err(Bad::Drew("wrong".into()))
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fundacad-app-test-{}-ways-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A session: tracers are made until one is good or bad, each named by its way.
fn session(dir: &Path, driver: &'static str, rays: Result<(), Bad>, bvh: Result<(), Bad>) -> (String, Verdict) {
    let failed: &'static Failed = Box::leak(Box::default());
    let mut ways = Ways::new(failed, Some(dir.into()));
    let mut made = String::new();
    loop {
        let mut t = Fake { rays: true, driver, rays_draw: rays.clone(), bvh_draws: bvh.clone() };
        t.rays = !avoids_rays(failed, Some(dir.into()), &t.key());
        made += if t.rays { "rays " } else { "bvh " };
        match ways.judge(&mut t, check) {
            Verdict::Again(why) => assert_eq!((why.as_str(), t.rays), ("wrong", true)),
            v => return (made, v),
        }
        assert!(made.len() < 40, "it never ends");
    }
}

#[test]
fn a_card_that_draws_right_keeps_its_rays() {
    let d = dir("none");
    for _ in 0..2 {
        assert_eq!(session(&d, "1", Ok(()), wrong()), ("rays ".into(), Verdict::Good));
    }
    assert!(!d.exists(), "nothing to remember");
}

#[test]
fn wrong_rays_go_over_to_the_own_bvh_and_the_next_start_goes_straight_there() {
    let d = dir("rays");
    assert_eq!(session(&d, "1", wrong(), Ok(())), ("rays bvh ".into(), Verdict::Good));
    assert_eq!(session(&d, "1", wrong(), Ok(())), ("bvh ".into(), Verdict::Good));
    assert_eq!(session(&d, "2", Ok(()), wrong()), ("rays ".into(), Verdict::Good), "a new driver is tried afresh");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_card_wrong_on_both_ways_is_bad_and_tried_again_at_the_next_start() {
    let d = dir("both");
    for _ in 0..2 {
        assert_eq!(session(&d, "1", wrong(), wrong()), ("rays bvh ".into(), Verdict::Bad(Bad::Drew("wrong".into()))));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rays_that_only_stopped_are_tried_again_at_the_next_start() {
    let d = dir("stopped");
    let stopped = || Err(Bad::Stopped("wrong".into()));
    for _ in 0..2 {
        assert_eq!(session(&d, "1", stopped(), Ok(())), ("rays bvh ".into(), Verdict::Good));
    }
    let _ = std::fs::remove_dir_all(&d);
}
