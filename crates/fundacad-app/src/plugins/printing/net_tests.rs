use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::plugins::printing::client::{self, PrinterKind};

const LOOPBACK: Link = Link(|ip| ip.is_loopback());

/// What the mock printer was sent.
#[derive(Debug)]
pub(crate) struct Seen {
    head: String,
    body: Vec<u8>,
}

impl Seen {
    pub(crate) fn line(&self) -> &str {
        self.head.lines().next().unwrap_or_default()
    }

    pub(crate) fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
        })
    }
}

/// A printer on 127.0.0.1 answering each request with the next of `replies`, (status, content type, body).
pub(crate) fn mock(replies: Vec<(u16, &'static str, &'static str)>) -> (u16, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, ct, body) in replies {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let seen = Seen { head, body: Vec::new() };
            let len = seen.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
            let mut buf = vec![0; len];
            reader.read_exact(&mut buf).unwrap();
            let _ = tx.send(Seen { body: buf, ..seen });
            let mut out = stream;
            let _ = write!(
                out,
                "HTTP/1.1 {status} X\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, rx)
}

fn printer(port: u16, kind: PrinterKind) -> PrinterConfig {
    PrinterConfig { id: "p".into(), name: "P".into(), host: "127.0.0.1".into(), port, kind, webcam_port: port }
}

#[test]
fn only_private_and_link_local_addresses_are_local() {
    let local = |s: &str| is_local(s.parse().unwrap());
    for ok in ["10.1.2.3", "172.16.0.9", "192.168.1.50", "169.254.10.1", "fd00::1", "fe80::1", "::ffff:192.168.0.2"] {
        assert!(local(ok), "{ok}");
    }
    for bad in ["127.0.0.1", "8.8.8.8", "0.0.0.0", "100.64.0.1", "::1", "2001:db8::1", "::ffff:8.8.8.8", "172.32.0.1"] {
        assert!(!local(bad), "{bad}");
    }
    assert!(!is_local(IpAddr::V4(Ipv4Addr::BROADCAST)) && !is_local(IpAddr::V6(Ipv6Addr::UNSPECIFIED)));
}

#[test]
fn a_name_is_refused_unless_every_address_is_local() {
    assert!(resolve_with("192.168.1.20", 80, is_local).is_ok());
    assert_eq!(
        resolve_with("127.0.0.1", 80, is_local).unwrap_err(),
        "127.0.0.1 is 127.0.0.1, which is not on the local network"
    );
    assert!(resolve_with("8.8.8.8", 80, is_local).is_err());
}

#[test]
fn the_app_never_reaches_loopback_or_the_internet() {
    let (port, rx) = mock(vec![(200, "application/json", "{}")]);
    let e = Link::LOCAL.probe(&printer(port, PrinterKind::Moonraker)).unwrap_err();
    assert_eq!(e.code, Code::Config);
    assert!(e.message.contains("not on the local network"), "{}", e.message);
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "nothing was sent");
    let bad = Request { host: "http://x".into(), ..client::server_info(&printer(1, PrinterKind::Moonraker)) };
    assert_eq!(Link::LOCAL.send(&bad).unwrap_err().code, Code::Config);
}

#[test]
fn a_u1_job_is_uploaded_then_started_with_its_map() {
    let (port, rx) = mock(vec![
        (201, "application/json", r#"{"result":{"item":{"path":"part.gcode"}}}"#),
        (200, "application/json", r#"{"state":"success","message":""}"#),
    ]);
    let opts = StartOpts { bed_level: true, ..Default::default() };
    let remote = LOOPBACK
        .upload_and_print(&printer(port, PrinterKind::MoonrakerU1), "part.gcode", b"G28\n".to_vec(), &[(0, 2)], opts)
        .unwrap();
    assert_eq!(remote, "part.gcode");
    let up = rx.recv().unwrap();
    assert_eq!(up.line(), "POST /server/files/upload HTTP/1.1");
    assert_eq!(up.header("host").as_deref(), Some(format!("127.0.0.1:{port}").as_str()));
    let ct = up.header("content-type").unwrap();
    let boundary = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
    let body = String::from_utf8(up.body).unwrap();
    assert!(body.starts_with(&format!("--{boundary}\r\n")));
    assert!(body.contains("name=\"print\"\r\n\r\nfalse\r\n"));
    assert!(body.contains("filename=\"part.gcode\"\r\nContent-Type: application/octet-stream\r\n\r\nG28\n\r\n"));
    let start = rx.recv().unwrap();
    assert_eq!(start.line(), "POST /server/files/start_local_print HTTP/1.1");
    let v: serde_json::Value = serde_json::from_slice(&start.body).unwrap();
    assert_eq!(v["options"]["map_table"], "[[0,2]]");
    assert_eq!(v["options"]["bed_level"], 1);
}

#[test]
fn a_plain_moonraker_job_starts_by_file_name() {
    let (port, rx) = mock(vec![(201, "application/json", "{}"), (200, "application/json", r#"{"result":"ok"}"#)]);
    LOOPBACK
        .upload_and_print(&printer(port, PrinterKind::Moonraker), "a b.gcode", vec![], &[], StartOpts::default())
        .unwrap();
    rx.recv().unwrap();
    assert_eq!(rx.recv().unwrap().line(), "POST /printer/print/start?filename=a_b.gcode HTTP/1.1");
}

#[test]
fn the_status_is_polled_and_parsed() {
    let (port, rx) = mock(vec![(
        200,
        "application/json",
        r#"{"result":{"status":{"print_stats":{"state":"printing","filename":"a.gcode"},"virtual_sdcard":{"progress":0.5}}}}"#,
    )]);
    let st = LOOPBACK.status(&printer(port, PrinterKind::MoonrakerU1)).unwrap();
    assert_eq!(client::status_line(&st).as_deref(), Some("Printing a.gcode, 50%"));
    assert_eq!(
        rx.recv().unwrap().line(),
        "GET /printer/objects/query?print_stats&virtual_sdcard&display_status HTTP/1.1"
    );
}

#[test]
fn each_failure_carries_its_real_reason() {
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = LOOPBACK.probe(&printer(gone, PrinterKind::MoonrakerU1)).unwrap_err();
    assert_eq!(e.code, Code::Unreachable);
    assert!(e.message.to_lowercase().contains("refused"), "{}", e.message);

    let (port, _rx) = mock(vec![(500, "text/plain", "klippy shutdown")]);
    let e = LOOPBACK.status(&printer(port, PrinterKind::MoonrakerU1)).unwrap_err();
    assert_eq!(
        e.message,
        "/printer/objects/query?print_stats&virtual_sdcard&display_status: HTTP 500, klippy shutdown"
    );

    let (port, _rx) = mock(vec![(200, "text/html", "<html></html>")]);
    let e = LOOPBACK.filaments(&printer(port, PrinterKind::MoonrakerU1)).unwrap_err();
    assert_eq!(e.code, Code::Protocol);
    assert!(e.message.starts_with("the reply is not JSON"), "{}", e.message);

    let (port, _rx) = mock(vec![(200, "text/html", "<p>")]);
    let r = LOOPBACK.send(&client::snapshot(&printer(port, PrinterKind::MoonrakerU1))).unwrap();
    assert_eq!(client::image_of(&r), Err("reply was not an image (text/html)".into()));

    let (port, _rx) = mock(vec![(201, "application/json", "{}"), (200, "application/json", r#"{"state":"busy"}"#)]);
    let e = LOOPBACK
        .upload_and_print(&printer(port, PrinterKind::MoonrakerU1), "a", vec![], &[], StartOpts::default())
        .unwrap_err();
    assert_eq!(client::send_failure(&e), "Printer is busy, job not sent: printer is busy");

    let (port, _rx) = mock(vec![(413, "text/plain", "too large")]);
    let e = LOOPBACK
        .upload_and_print(&printer(port, PrinterKind::MoonrakerU1), "a", vec![], &[], StartOpts::default())
        .unwrap_err();
    assert_eq!(client::send_failure(&e), "Print rejected: upload failed: HTTP 413, too large");
}

#[test]
fn the_error_chain_keeps_every_cause() {
    let io = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "No route to host (os error 65)");
    assert_eq!(error_chain(&io), "No route to host (os error 65)");
    assert!(explain_connect_error("No route to host (os error 65)", true).contains("Local Network"));
    assert_eq!(explain_connect_error("refused", true), "refused");
}

#[test]
fn a_printer_that_never_answers_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hold = std::thread::spawn(move || listener.accept().map(|(s, _)| s));
    let req = client::Request {
        timeout: Duration::from_millis(300),
        ..client::server_info(&printer(port, PrinterKind::MoonrakerU1))
    };
    let started = std::time::Instant::now();
    let e = LOOPBACK.send(&req).unwrap_err();
    assert_eq!(e.code, Code::Unreachable);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    drop(hold.join());
}

#[test]
fn port_zero_is_refused_before_connecting() {
    let e = LOOPBACK.probe(&printer(0, PrinterKind::MoonrakerU1)).unwrap_err();
    assert_eq!(e.code, Code::Config);
    assert!(e.message.contains("port"), "{}", e.message);
}

#[test]
fn a_name_is_tried_on_every_checked_address() {
    let (port, rx) = mock(vec![(200, "application/json", r#"{"result":{"klippy_connected":true}}"#)]);
    let cfg = PrinterConfig { host: "localhost".into(), ..printer(port, PrinterKind::MoonrakerU1) };
    assert!(LOOPBACK.probe(&cfg).unwrap().online);
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(seen.header("host").as_deref(), Some(format!("localhost:{port}").as_str()));
}

#[test]
fn an_open_port_passes_the_probe() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let open = listener.local_addr().unwrap();
    let got = reachable(vec![open], Duration::from_secs(2)).unwrap();
    assert_eq!(got, vec![open]);
}

#[cfg(windows)]
#[test]
fn a_refused_port_fails_the_probe_fast_on_windows() {
    let refused = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let open_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let open = open_listener.local_addr().unwrap();
    let t = std::time::Instant::now();
    assert!(reachable(vec![refused], Duration::from_secs(5)).is_err());
    assert!(t.elapsed() < Duration::from_millis(500), "took {:?}", t.elapsed());
    assert_eq!(reachable(vec![refused, open], Duration::from_secs(5)).unwrap(), vec![open]);
}

#[cfg(windows)]
#[test]
fn the_probe_spends_one_timeout_across_every_address() {
    let silent: SocketAddr = "192.0.2.1:9".parse().unwrap();
    let t = std::time::Instant::now();
    assert!(reachable(vec![silent; 8], Duration::from_millis(300)).is_err());
    assert!(t.elapsed() < Duration::from_millis(1200), "took {:?}", t.elapsed());
}
