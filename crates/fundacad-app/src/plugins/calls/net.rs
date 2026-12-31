//! One HTTP request of a package, to an address its manifest or the local network allows: the name is resolved once,
//! every address it stands for is checked and the connection pinned to them, with no redirects and no proxy. Run it
//! off the UI thread.

#[cfg(test)]
#[path = "net_tests.rs"]
pub mod tests;

use std::io::Read as _;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ureq::unversioned::transport::DefaultConnector;

use super::CANCELLED;
use crate::plugins::ledger::{LOCAL, NETWORK};
use crate::plugins::onshape::web;
use crate::plugins::printing::{client, net};

pub const MAX_ANSWER: usize = 16 << 20;
pub const MAX_BODY: usize = 64 << 20;
const MAX_URL: usize = 8 << 10;
const MAX_HEADERS: usize = 64;
const MAX_HEADER_BYTES: usize = 32 << 10;
const MAX_TIMEOUT_MS: u32 = 900_000;
const TIMEOUT_MS: u32 = 30_000;
const METHODS: [&str; 6] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];
/// The connection's own headers, which would let a request pass for one to another host.
const HOST_HEADERS: [&str; 8] =
    ["connection", "content-length", "expect", "host", "proxy-authorization", "te", "transfer-encoding", "upgrade"];

/// The address a url reaches, and the grant it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub grant: &'static str,
    pub host: String,
    pub port: u16,
}

impl Target {
    /// What the person is asked about: the host, with a port that is not the usual one.
    pub fn item(&self) -> String {
        match (self.grant, self.port) {
            (NETWORK, 443) | (LOCAL, 80) => self.host.clone(),
            _ => format!("{}:{}", self.host, self.port),
        }
    }

    pub fn origin(&self) -> String {
        let scheme = if self.grant == NETWORK { "https" } else { "http" };
        format!("{scheme}://{}", self.item())
    }
}

/// Where `url` goes: over https to one of `hosts` by name, or over http to a device by name or address. Whether that
/// is on the local network shows when it is resolved.
pub fn target(url: &str, hosts: &[String]) -> Result<Target, String> {
    if url.len() > MAX_URL {
        return Err(format!("the address is longer than {} KB", MAX_URL >> 10));
    }
    let uri: ureq::http::Uri = url.parse().map_err(|_| "the address does not read as a url".to_string())?;
    let authority = uri.authority().map(|a| a.as_str()).unwrap_or_default();
    if authority.contains('@') {
        return Err("the address may not carry a user name".into());
    }
    match uri.scheme_str() {
        Some("https") => Ok(Target { grant: NETWORK, host: web::check_target(url, hosts)?, port: 443 }),
        Some("http") => {
            let host = uri.host().unwrap_or_default().to_ascii_lowercase();
            if !client::valid_host(&host) {
                return Err(format!("{host:?} is not a host name or IPv4 address"));
            }
            match authority.rsplit_once(':').map(|(_, port)| port.parse::<u16>()) {
                None => Ok(Target { grant: LOCAL, host, port: 80 }),
                Some(Ok(port)) if port > 0 => Ok(Target { grant: LOCAL, host, port }),
                Some(_) => Err("the port is not between 1 and 65535".into()),
            }
        }
        _ => Err("only https:// and http:// addresses can be reached".into()),
    }
}

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub target: Target,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout: Duration,
}

/// The names of the keys a header value stands for, None when a place is not closed or named.
pub fn secrets_in(value: &str) -> Option<Vec<&str>> {
    value.split("{secret:").skip(1).map(|rest| rest.split_once('}').map(|(name, _)| name)).collect()
}

impl Ask {
    pub fn new(
        target: Target,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        timeout_ms: u32,
    ) -> Result<Ask, String> {
        if !METHODS.contains(&method.as_str()) {
            return Err(format!("the method is not one of {}", METHODS.join(", ")));
        }
        let sum: usize = headers.iter().map(|(k, v)| k.len() + v.len()).sum();
        if headers.len() > MAX_HEADERS || sum > MAX_HEADER_BYTES {
            return Err(format!("at most {MAX_HEADERS} headers of {} KB together", MAX_HEADER_BYTES >> 10));
        }
        for (name, value) in &headers {
            let known = ureq::http::HeaderName::from_bytes(name.as_bytes()).map_err(|_| "a header's name is wrong")?;
            if HOST_HEADERS.contains(&known.as_str()) {
                return Err(format!("the header {known} is the host's own"));
            }
            if ureq::http::HeaderValue::from_str(value).is_err() || secrets_in(value).is_none() {
                return Err(format!("the value of the header {known} is wrong"));
            }
        }
        if body.len() > MAX_BODY {
            return Err(format!("the request is larger than {} MB", MAX_BODY >> 20));
        }
        let ms = if timeout_ms == 0 { TIMEOUT_MS } else { timeout_ms.min(MAX_TIMEOUT_MS) };
        Ok(Ask { target, method, url, headers, body, timeout: Duration::from_millis(ms.into()) })
    }

    /// Puts the keys in where headers name them.
    pub fn fill(&mut self, key: impl Fn(&str) -> Result<String, String>) -> Result<(), String> {
        for (_, value) in &mut self.headers {
            let mut out = String::new();
            let mut rest = value.as_str();
            while let Some((before, named)) = rest.split_once("{secret:") {
                let (name, after) = named.split_once('}').ok_or("a header names no key")?;
                out.push_str(before);
                out.push_str(&key(name)?);
                rest = after;
            }
            out.push_str(rest);
            *value = out;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
pub struct Got {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The addresses a grant reaches: public ones over https, private and link local ones over http, never this computer.
pub fn rule(grant: &str) -> fn(IpAddr) -> bool {
    #[cfg(test)]
    if let Some(any) = tests::RULE.get() {
        return any;
    }
    if grant == NETWORK {
        web::is_public
    } else {
        net::is_local
    }
}

fn resolve(t: &Target, allowed: fn(IpAddr) -> bool) -> Result<Vec<SocketAddr>, String> {
    let host = &t.host;
    let addrs: Vec<SocketAddr> =
        (host.as_str(), t.port).to_socket_addrs().map_err(|e| format!("{host} could not be found: {e}"))?.collect();
    if addrs.is_empty() {
        return Err(format!("{host} could not be found"));
    }
    if let Some(bad) = addrs.iter().find(|a| !allowed(a.ip())) {
        let kind = if t.grant == NETWORK { "a public address" } else { "on the local network" };
        return Err(format!("{host} is {}, which is not {kind}", bad.ip()));
    }
    Ok(addrs)
}

pub fn send(
    ask: Ask,
    allowed: fn(IpAddr) -> bool,
    stop: &AtomicBool,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<Got, String> {
    let secure = ask.target.grant == NETWORK;
    let addrs = resolve(&ask.target, allowed)?;
    let said = |chain: String| net::explain_connect_error(&chain, cfg!(target_os = "macos"));
    if stop.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(ask.timeout))
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .https_only(secure)
        .user_agent("FundaCAD")
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::new(), net::Pinned(addrs));
    let mut request = ureq::http::Request::builder().method(ask.method.as_str()).uri(&ask.url);
    for (name, value) in &ask.headers {
        request = request.header(name, value);
    }
    let request = request.body(ask.body).map_err(|_| "the request does not read".to_string())?;
    let reply = agent.run(request).map_err(|e| match &e {
        ureq::Error::Io(io) => said(net::error_chain(io)),
        other => said(net::error_chain(other)),
    })?;
    let status = reply.status().as_u16();
    let headers: Vec<(String, String)> = reply
        .headers()
        .iter()
        .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
        .collect();
    let total = reply.body().content_length();
    let too_big = || format!("the answer is larger than {} MB", MAX_ANSWER >> 20);
    if total.is_some_and(|n| n > MAX_ANSWER as u64) {
        return Err(too_big());
    }
    let mut reader = reply.into_body().into_reader();
    let mut body = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let n = reader.read(&mut chunk).map_err(|e| said(net::error_chain(&e)))?;
        if n == 0 {
            break;
        }
        if body.len() + n > MAX_ANSWER {
            return Err(too_big());
        }
        body.extend_from_slice(&chunk[..n]);
        progress(body.len() as u64, total);
    }
    Ok(Got { status, headers, body })
}
