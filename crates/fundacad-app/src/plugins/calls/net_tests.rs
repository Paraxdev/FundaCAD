use std::cell::Cell;
use std::io::Write as _;
use std::net::{Ipv4Addr, TcpListener};

use super::*;
use crate::plugins::printing::net::tests::mock;

thread_local! {
    /// Lets a test reach a server on this computer, which no grant does.
    pub static RULE: Cell<Option<fn(IpAddr) -> bool>> = const { Cell::new(None) };
}

fn hosts() -> Vec<String> {
    vec!["api.example.com".into()]
}

fn ask(url: &str, headers: &[(&str, &str)]) -> Result<Ask, String> {
    let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Ask::new(target(url, &hosts())?, "GET".into(), url.into(), headers, Vec::new(), 5000)
}

fn go(a: Ask) -> Result<Got, String> {
    send(a, |_| true, &AtomicBool::new(false), &|_, _| {})
}

#[test]
fn an_address_needs_the_grant_of_where_it_leads() {
    let https = target("https://api.example.com/v1?x=1", &hosts()).unwrap();
    assert_eq!((https.grant, https.item().as_str()), (NETWORK, "api.example.com"));
    let local = target("http://192.168.1.20/api", &hosts()).unwrap();
    assert_eq!((local.grant, local.item().as_str()), (LOCAL, "192.168.1.20"));
    let port = target("http://Printer.local:7125/", &hosts()).unwrap();
    assert_eq!((port.item().as_str(), port.origin().as_str()), ("printer.local:7125", "http://printer.local:7125"));
    for bad in [
        "https://example.com/",
        "https://api.example.com.evil.com/",
        "https://api.example.com@evil.com/",
        "https://api.example.com:8443/",
        "http://user@192.168.1.20/",
        "http://192.168.1.20:0/",
        "http://192.168.1.20:99999/",
        "http://[::1]/",
        "ftp://192.168.1.20/",
        "file:///C:/secret.txt",
        "192.168.1.20",
        "",
    ] {
        assert!(target(bad, &hosts()).is_err(), "{bad}");
    }
}

#[test]
fn a_grant_reaches_only_its_own_kind_of_address_and_never_this_computer() {
    let this = Ipv4Addr::LOCALHOST.into();
    let device = Ipv4Addr::new(192, 168, 1, 20).into();
    let public = Ipv4Addr::new(93, 184, 216, 34).into();
    assert_eq!([this, device, public].map(rule(LOCAL)), [false, true, false]);
    assert_eq!([this, device, public].map(rule(NETWORK)), [false, false, true]);
    let why = send(ask("http://localhost/", &[]).unwrap(), rule(LOCAL), &AtomicBool::new(false), &|_, _| {});
    assert!(why.unwrap_err().contains("not on the local network"));
}

#[test]
fn headers_of_the_connection_line_breaks_and_open_secrets_are_refused() {
    for bad in [("Host", "evil.com"), ("content-length", "5"), ("X", "a\r\nY: b"), ("X Y", "a"), ("X", "{secret:a")] {
        assert!(ask("http://192.168.1.20/", &[bad]).is_err(), "{bad:?}");
    }
    let mut a = ask("http://192.168.1.20/", &[("Authorization", "Basic {secret:a}.{secret:b}!")]).unwrap();
    assert_eq!(secrets_in(&a.headers[0].1), Some(vec!["a", "b"]));
    // What a key holds is not read for further names.
    a.fill(|name| Ok(if name == "a" { "{secret:b}".into() } else { "2".into() })).unwrap();
    assert_eq!(a.headers[0].1, "Basic {secret:b}.2!");
}

#[test]
fn a_redirect_is_handed_back_and_not_followed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut head = [0; 1024];
        let _ = std::io::Read::read(&mut s, &mut head);
        let _ = s.write_all(b"HTTP/1.1 302 X\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n");
    });
    let got = go(ask(&url, &[]).unwrap()).unwrap();
    assert_eq!(got.status, 302);
    assert!(got.headers.contains(&("location".into(), "http://127.0.0.1:1/".into())));
}

#[test]
fn an_answer_past_the_cap_ends_the_request() {
    for declared in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut head = [0; 1024];
            let _ = std::io::Read::read(&mut s, &mut head);
            let length = if declared { format!("Content-Length: {}\r\n", MAX_ANSWER + 1) } else { String::new() };
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nConnection: close\r\n{length}\r\n").as_bytes());
            let part = vec![b'x'; 1 << 20];
            while s.write_all(&part).is_ok() {}
        });
        assert!(go(ask(&url, &[]).unwrap()).unwrap_err().contains("larger than 16 MB"), "{declared}");
    }
}

#[test]
fn an_answer_comes_back_whole_with_its_status() {
    let (port, seen) = mock(vec![(404, "text/plain", "no such page")]);
    let got = go(ask(&format!("http://127.0.0.1:{port}/x?y=1"), &[("X-Probe", "1")]).unwrap()).unwrap();
    assert_eq!((got.status, got.body.as_slice()), (404, &b"no such page"[..]));
    let seen = seen.recv().unwrap();
    assert_eq!((seen.line(), seen.header("x-probe").as_deref()), ("GET /x?y=1 HTTP/1.1", Some("1")));
}
