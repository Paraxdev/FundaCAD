use std::net::IpAddr;

use fundacad_lib::plugins::localnet::{error_chain, explain_connect_error, is_local, target_of};

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn only_local_addresses_are_local() {
    for ok in ["192.168.0.46", "10.1.2.3", "172.16.0.1", "169.254.10.10", "fd00::1", "fe80::1", "::ffff:192.168.1.2"] {
        assert!(is_local(ip(ok)), "{ok}");
    }
    for bad in ["127.0.0.1", "8.8.8.8", "172.32.0.1", "::1", "2001:db8::1", "0.0.0.0", "::ffff:8.8.8.8"] {
        assert!(!is_local(ip(bad)), "{bad}");
    }
}

#[test]
fn targets_are_http_with_a_host_and_port() {
    let t = |s: &str| target_of(&reqwest::Url::parse(s).unwrap());
    assert_eq!(t("http://192.168.0.46:7125/x").unwrap(), ("192.168.0.46".into(), 7125, Some(ip("192.168.0.46"))));
    assert_eq!(t("http://device.local/").unwrap().1, 80);
    assert_eq!(t("http://[fe80::1]:8080/").unwrap().2, Some(ip("fe80::1")));
    assert!(t("file:///etc/passwd").is_err());
    assert!(t("http://user:pw@192.168.0.2/").is_err());
}

#[derive(Debug)]
struct Layer(&'static str, Option<Box<Layer>>);

impl std::fmt::Display for Layer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Layer {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.1.as_deref().map(|l| l as &(dyn std::error::Error + 'static))
    }
}

#[test]
fn a_connect_error_names_the_io_error_under_it() {
    let e = Layer(
        "error sending request",
        Some(Box::new(Layer("client error (Connect)", Some(Box::new(Layer("No route to host (os error 65)", None)))))),
    );
    assert_eq!(error_chain(&e), "error sending request: client error (Connect): No route to host (os error 65)");
    assert_eq!(error_chain(&Layer("plain", None)), "plain");
}

#[test]
fn macos_no_route_to_host_hints_at_local_network_access() {
    let chain = "error sending request: client error (Connect): No route to host (os error 65)";
    let on_mac = explain_connect_error(chain, true);
    assert!(on_mac.starts_with(chain), "{on_mac}");
    assert!(on_mac.contains("Local Network"), "{on_mac}");
    assert_eq!(explain_connect_error(chain, false), chain);
    let refused = "error sending request: client error (Connect): Connection refused (os error 61)";
    assert_eq!(explain_connect_error(refused, true), refused);
}
