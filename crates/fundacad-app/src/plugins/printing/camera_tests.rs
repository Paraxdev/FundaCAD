use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;

use super::*;
use crate::plugins::printing::client::PrinterKind;

const LOOPBACK: Link = Link(|ip| ip.is_loopback());

fn jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(4, 3, image::Rgb([200, 10, 20]));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

/// A camera on 127.0.0.1 answering each request with the next of `replies`, (status, content type, body).
fn camera(replies: Vec<(u16, &'static str, Vec<u8>)>) -> PrinterConfig {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for (status, ct, body) in replies {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let mut out = stream;
            let ct = if ct.is_empty() { String::new() } else { format!("Content-Type: {ct}\r\n") };
            let _ =
                write!(out, "HTTP/1.1 {status} X\r\n{ct}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = out.write_all(&body);
        }
    });
    PrinterConfig {
        id: "cam".into(),
        name: "Cam".into(),
        host: "127.0.0.1".into(),
        port: 1,
        kind: PrinterKind::MoonrakerU1,
        webcam_port: port,
    }
}

#[test]
fn a_snapshot_is_fetched_and_decoded() {
    let cfg = camera(vec![(200, "image/jpeg", jpeg()), (200, "application/octet-stream", jpeg()), (200, "", jpeg())]);
    for _ in 0..3 {
        let frame = grab(LOOPBACK, &cfg, false).unwrap();
        assert_eq!((frame.size(0).width.0, frame.size(0).height.0), (4, 3));
    }
}

#[test]
fn a_failed_snapshot_carries_its_real_reason() {
    let cfg = camera(vec![
        (503, "text/plain", b"busy".to_vec()),
        (200, "text/html", b"<html>login</html>".to_vec()),
        (200, "application/json", b"{}".to_vec()),
        (200, "image/jpeg", b"\xff\xd8 not really".to_vec()),
    ]);
    assert_eq!(grab(LOOPBACK, &cfg, false).unwrap_err(), "HTTP 503");
    assert_eq!(grab(LOOPBACK, &cfg, false).unwrap_err(), "reply was not an image (text/html)");
    assert_eq!(grab(LOOPBACK, &cfg, false).unwrap_err(), "reply was not an image (application/json)");
    assert!(grab(LOOPBACK, &cfg, false).unwrap_err().starts_with("image could not be decoded"));
}

#[test]
fn a_camera_off_the_local_network_is_refused_with_why() {
    let mut cfg = camera(vec![]);
    cfg.host = "8.8.8.8".into();
    let why = grab(Link::LOCAL, &cfg, true).unwrap_err();
    assert!(!why.is_empty() && why != "reply was not an image", "{why}");
}

#[test]
fn decoding_swaps_to_bgra() {
    let f = decode(&jpeg()).unwrap();
    let p = f.buffer().get_pixel(0, 0).0;
    assert!(p[2] > 150 && p[0] < 80, "{p:?}");
}

#[test]
fn three_failures_in_a_row_end_the_run_with_the_last_reason() {
    let mut p = Poller::default();
    let run = p.start("u1");
    assert_eq!(p.record(run, Err("HTTP 503")), Step::Wait);
    assert_eq!(p.record(run, Ok(())), Step::Frame);
    assert_eq!(p.record(run, Err("HTTP 503")), Step::Wait);
    assert_eq!(p.record(run, Err("timed out")), Step::Wait);
    assert_eq!(
        p.record(run, Err("reply was not an image (text/html)")),
        Step::Offline("reply was not an image (text/html)".into())
    );
    assert!(!p.live(run));
    assert_eq!(p.printer(), Some("u1"), "the panel stays on the printer to show why");
    assert_eq!(p.record(run, Ok(())), Step::Stale);
}

#[test]
fn a_stopped_or_replaced_run_is_never_followed_again() {
    let mut p = Poller::default();
    let first = p.start("u1");
    let second = p.start("u2");
    assert!(!p.live(first) && p.live(second));
    assert_eq!(p.record(first, Ok(())), Step::Stale);
    assert_eq!(p.record(first, Err("x")), Step::Stale);
    p.stop();
    assert!(!p.live(second));
    assert_eq!(p.printer(), None);
    assert_eq!(p.record(second, Ok(())), Step::Stale);
}

#[test]
fn a_retry_starts_a_fresh_count() {
    let mut p = Poller::default();
    let run = p.start("u1");
    for _ in 0..MAX_FAILS {
        p.record(run, Err("x"));
    }
    let again = p.start("u1");
    assert_eq!(p.record(again, Err("x")), Step::Wait);
    assert_eq!(p.record(again, Err("x")), Step::Wait);
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::GrayImage::new(w, h);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn a_frame_larger_than_a_4k_camera_is_refused_before_it_is_decoded() {
    assert!(decode(&png(MAX_SIDE, 2)).is_ok());
    let why = decode(&png(MAX_SIDE + 1, 1)).err().unwrap();
    assert!(why.starts_with("image could not be decoded"), "{why}");
}

#[test]
fn hostile_bytes_are_an_error_not_a_panic() {
    let whole = png(16, 16);
    for cut in [0, 8, 20, 33, whole.len() / 2] {
        assert!(decode(&whole[..cut]).is_err(), "cut at {cut}");
    }
    let mut flipped = jpeg();
    for b in flipped.iter_mut().skip(20).step_by(7) {
        *b ^= 0x5a;
    }
    let _ = decode(&flipped);
    let _ = decode(&[0xff, 0xd8, 0xff, 0xc0, 0, 0x11, 8, 0xff, 0xff, 0xff, 0xff, 3]);
}

#[test]
fn only_a_snapshot_of_unknown_reachability_probes() {
    let mut p = Poller::default();
    let run = p.start("u1");
    assert!(p.probe(), "the first connect to a host");
    assert_eq!(p.record(run, Ok(())), Step::Frame);
    assert!(!p.probe());
    assert_eq!(p.record(run, Ok(())), Step::Frame);
    assert!(!p.probe(), "a reachable camera stays unprobed");
    assert_eq!(p.record(run, Err("timed out")), Step::Wait);
    assert!(p.probe(), "a failure makes reachability unknown again");
    assert_eq!(p.record(run, Ok(())), Step::Frame);
    assert!(!p.probe());
    let again = p.start("u2");
    assert!(p.probe(), "a new run starts unknown");
    assert_eq!(p.record(run, Err("x")), Step::Stale);
    assert_eq!(p.record(again, Ok(())), Step::Frame);
    assert_eq!(p.record(run, Err("x")), Step::Stale);
    assert!(!p.probe(), "a stale result does not touch it");
}
