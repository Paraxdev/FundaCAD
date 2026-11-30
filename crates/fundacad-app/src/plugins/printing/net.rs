//! One blocking HTTP request to a printer, FundaCAD 1's localnet.rs: every address the host resolves to must be private
//! or link local and the request is pinned to it, with no redirects, no proxy and no loopback, so this never becomes a
//! general web client. Run it off the UI thread.

#[cfg(test)]
#[path = "net_tests.rs"]
mod tests;

use std::io::Read as _;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::client::{
    fail, filaments_query, form_body, interpret_start_reply, json_of, parse_filaments, parse_probe, parse_status,
    print_start, remote_file_name, require_ok, server_info, start_local_print, status_query, upload, valid_host, Body,
    Code, PrintStatus, PrinterConfig, PrinterError, PrinterKind, ProbeInfo, Request, Response, StartOpts,
    ToolheadFilament,
};

const MAX_RESPONSE: u64 = 64 * 1024 * 1024;

/// Private, unique local or link local. Not loopback, not anything routable.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Every address `host` resolves to, refused unless `allowed` takes all of them.
pub fn resolve_with(host: &str, port: u16, allowed: fn(IpAddr) -> bool) -> Result<Vec<SocketAddr>, String> {
    let addrs: Vec<SocketAddr> =
        (host, port).to_socket_addrs().map_err(|e| format!("{host} could not be resolved: {e}"))?.collect();
    if addrs.is_empty() {
        return Err(format!("{host} resolved to no address"));
    }
    if let Some(bad) = addrs.iter().find(|a| !allowed(a.ip())) {
        return Err(format!("{host} is {}, which is not on the local network", bad.ip()));
    }
    Ok(addrs)
}

/// An error's text and every cause under it, so a connect failure says "No route to host" and not only that sending
/// failed.
pub fn error_chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut out = e.to_string();
    let mut next = e.source();
    while let Some(cause) = next {
        let text = cause.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        next = cause.source();
    }
    out
}

/// macOS answers a connect its Local Network privacy check refuses with EHOSTUNREACH, which looks like a dead host.
pub fn explain_connect_error(chain: &str, macos: bool) -> String {
    let unreachable = chain.contains("No route to host") || chain.contains("(os error 65)");
    if macos && unreachable {
        format!("{chain}. macOS may be blocking local network access for FundaCAD, check System Settings, Privacy and Security, Local Network")
    } else {
        chain.to_string()
    }
}

/// One request under the address rule `allowed`, so a test can reach a server on loopback.
pub fn send_to(req: &Request, allowed: fn(IpAddr) -> bool) -> Result<Response, PrinterError> {
    let out = exchange(req, allowed);
    if let Err(e) = &out {
        log::warn!("printer request {} {}: {}", req.method, req.url(), e.message);
    }
    out
}

fn exchange(req: &Request, allowed: fn(IpAddr) -> bool) -> Result<Response, PrinterError> {
    if !valid_host(&req.host) {
        return Err(fail(Code::Config, format!("invalid host {:?} (bare IP/hostname only)", req.host)));
    }
    if req.port == 0 {
        return Err(fail(Code::Config, "the port must be between 1 and 65535"));
    }
    let addrs = resolve_with(&req.host, req.port, allowed).map_err(|e| fail(Code::Config, e))?;
    let url = format!("http://{}:{}{}", req.host, req.port, req.path);

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(req.timeout))
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::new(), Pinned(addrs));
    let unreachable = |e: ureq::Error| {
        let chain = match &e {
            ureq::Error::Io(io) => error_chain(io),
            other => error_chain(other),
        };
        fail(Code::Unreachable, explain_connect_error(&chain, cfg!(target_os = "macos")))
    };
    let resp = match (&req.body, req.method) {
        (Body::Empty, "GET") => agent.get(&url).call(),
        (Body::Empty, _) => agent.post(&url).send_empty(),
        (Body::Json(v), _) => agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(serde_json::to_vec(v).unwrap_or_default().as_slice()),
        (Body::Form(parts), _) => {
            let boundary = format!("----FundaCAD{:016x}", boundary_seed());
            agent
                .post(&url)
                .header("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
                .send(form_body(parts, &boundary).as_slice())
        }
    }
    .map_err(unreachable)?;

    let status = resp.status().as_u16();
    let content_type = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let mut body = Vec::new();
    resp.into_body()
        .into_reader()
        .take(MAX_RESPONSE + 1)
        .read_to_end(&mut body)
        .map_err(|e| fail(Code::Unreachable, error_chain(&e)))?;
    if body.len() as u64 > MAX_RESPONSE {
        return Err(fail(Code::Protocol, format!("the reply is larger than {MAX_RESPONSE} bytes")));
    }
    Ok(Response { status, content_type, body })
}

/// Hands ureq the addresses the guard checked, so the connection goes to one of them and a second lookup cannot
/// rebind the name. Keeping the resolved `SocketAddr`s also keeps an IPv6 link local scope id.
#[derive(Debug)]
struct Pinned(Vec<SocketAddr>);

impl Resolver for Pinned {
    fn resolve(&self, _: &Uri, _: &Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(16) {
            out.push(*a);
        }
        Ok(out)
    }
}

fn boundary_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

/// The printer calls over one address rule, `Link::LOCAL` for the app.
#[derive(Clone, Copy)]
pub struct Link(pub fn(IpAddr) -> bool);

impl Link {
    pub const LOCAL: Link = Link(is_local);

    pub fn send(self, req: &Request) -> Result<Response, PrinterError> {
        send_to(req, self.0)
    }

    fn query(self, req: &Request) -> Result<serde_json::Map<String, serde_json::Value>, PrinterError> {
        let r = self.send(req)?;
        require_ok(&r, Code::Protocol, &req.path).and_then(|_| json_of(&r)).inspect_err(|e| {
            log::warn!("printer request {}: {}", req.url(), e.message);
        })
    }

    pub fn probe(self, cfg: &PrinterConfig) -> Result<ProbeInfo, PrinterError> {
        self.query(&server_info(cfg)).map(|v| parse_probe(&v))
    }

    pub fn status(self, cfg: &PrinterConfig) -> Result<PrintStatus, PrinterError> {
        self.query(&status_query(cfg)).map(|v| parse_status(&v))
    }

    pub fn filaments(self, cfg: &PrinterConfig) -> Result<Vec<ToolheadFilament>, PrinterError> {
        self.query(&filaments_query(cfg)).and_then(|v| parse_filaments(&v))
    }

    /// Uploads a sliced job and starts it. `map_table` is (logical extruder, physical toolhead) pairs.
    pub fn upload_and_print(
        self,
        cfg: &PrinterConfig,
        name: &str,
        bytes: Vec<u8>,
        map_table: &[(usize, usize)],
        opts: StartOpts,
    ) -> Result<String, PrinterError> {
        let remote = remote_file_name(name);
        let out = self.upload_and_start(cfg, &remote, bytes, map_table, opts);
        if let Err(e) = &out {
            log::warn!("printer {} ({}): sending {remote} failed: {}", cfg.id, cfg.host, e.message);
        }
        out.map(|_| remote)
    }

    fn upload_and_start(
        self,
        cfg: &PrinterConfig,
        remote: &str,
        bytes: Vec<u8>,
        map_table: &[(usize, usize)],
        opts: StartOpts,
    ) -> Result<(), PrinterError> {
        let up = self.send(&upload(cfg, remote, bytes))?;
        require_ok(&up, Code::Rejected, "upload failed")?;
        if cfg.kind == PrinterKind::MoonrakerU1 {
            let r = self.send(&start_local_print(cfg, remote, map_table, opts))?;
            let v = match json_of(&r) {
                Ok(v) => v,
                Err(e) => return Err(require_ok(&r, Code::Rejected, "start failed").err().unwrap_or(e)),
            };
            return match interpret_start_reply(&v) {
                Some(e) => Err(e),
                None => Ok(()),
            };
        }
        let r = self.send(&print_start(cfg, remote))?;
        require_ok(&r, Code::Rejected, "start failed")
    }
}
