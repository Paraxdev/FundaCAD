//! The native half of the `network` grant, FundaCAD 1's web.rs: one HTTPS request to a host the manifest names. Public
//! addresses only, pinned to the checked ones, and redirects go back to the client to sign. Headers carry credentials,
//! so nothing here logs them. Run it off the UI thread.

#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;

use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::client::{host_of, Transport, WebRequest, WebResponse};

const MAX_TEXT: u64 = 64 * 1024 * 1024;
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_TIMEOUT_MS: u64 = 900_000;
const STALE: Duration = Duration::from_secs(24 * 3600);

/// `host` is on `list`, where an entry with a leading dot stands for exactly one level of subdomain.
pub fn host_allowed(host: &str, list: &[String]) -> bool {
    let host = host.to_ascii_lowercase();
    list.iter().any(|entry| {
        let entry = entry.to_ascii_lowercase();
        if entry.starts_with('.') {
            host.strip_suffix(entry.as_str()).is_some_and(|label| !label.is_empty() && !label.contains('.'))
        } else {
            host == entry
        }
    })
}

/// The URL is https and names an allowed host by name, with no port or user. Gives the host.
pub fn check_target(url: &str, hosts: &[String]) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("only https addresses may be reached".into());
    }
    let host = host_of(url);
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')) {
        return Err(format!("{host:?} is not a host name"));
    }
    if host.parse::<IpAddr>().is_ok() {
        return Err(format!("{host} is an address, not a host name"));
    }
    if !host_allowed(host, hosts) {
        return Err(format!("{host} is not one of the hosts this plugin may reach"));
    }
    Ok(host.to_ascii_lowercase())
}

fn is_local(ip: IpAddr) -> bool {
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

/// The IPv4 address inside a mapped, compatible, NAT64 or 6to4 IPv6 one.
fn embedded_ipv4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let tail = |hi: u16, lo: u16| Some(Ipv4Addr::from(((hi as u32) << 16) | lo as u32));
    match v6.segments() {
        [0, 0, 0, 0, 0, 0xffff, hi, lo] | [0, 0, 0, 0, 0, 0, hi, lo] | [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => {
            tail(hi, lo)
        }
        [0x2002, hi, lo, ..] => tail(hi, lo),
        _ => None,
    }
}

pub fn is_public(ip: IpAddr) -> bool {
    let v4 = match ip {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(v6) => embedded_ipv4(v6),
    };
    let special = match (ip, v4) {
        (_, Some(v4)) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] & 0xfe) == 18)
        }
        (IpAddr::V6(v6), None) => {
            let s = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xffc0) == 0xfec0
                || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
                || (s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8))
                || (s[0] == 0x100 && s[1..4] == [0, 0, 0])
        }
        _ => false,
    };
    !special && !is_local(v4.map(IpAddr::V4).unwrap_or(ip))
}

fn resolve_public(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let addrs: Vec<SocketAddr> =
        (host, port).to_socket_addrs().map_err(|e| format!("{host} could not be resolved: {e}"))?.collect();
    if addrs.is_empty() {
        return Err(format!("{host} resolved to no address"));
    }
    if let Some(bad) = addrs.iter().find(|a| !is_public(a.ip())) {
        return Err(format!("{host} is {}, which is not a public address", bad.ip()));
    }
    Ok(addrs)
}

/// Hands ureq the addresses the guard checked, so a second lookup cannot rebind the name.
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

/// Downloads left behind by an import that never finished.
pub fn sweep_stale(dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > STALE);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn safe_name(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= 100
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !windows_device(name);
    if ok {
        Ok(name)
    } else {
        Err(format!("not a file name: {name:?}"))
    }
}

/// `CON.step` or `com1.part` name a device on Windows, whatever the extension.
fn windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

/// Deletes a file the transport saved, once the import is done with it.
pub fn remove_download(dir: &Path, path: &Path) {
    if path.parent() == Some(dir) {
        let _ = std::fs::remove_file(path);
    }
}

/// HTTPS to the manifest's hosts, saving downloads into `downloads`.
pub struct Web {
    pub hosts: Vec<String>,
    pub downloads: PathBuf,
}

impl Web {
    fn save(&self, reader: &mut impl std::io::Read, path: &Path, host: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.downloads).map_err(|e| format!("{}: {e}", self.downloads.display()))?;
        sweep_stale(&self.downloads, SystemTime::now());
        let tmp = path.with_extension("part");
        let written = (|| {
            let mut file = std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            let len =
                std::io::copy(&mut reader.take(MAX_DOWNLOAD + 1), &mut file).map_err(|e| format!("{host}: {e}"))?;
            if len > MAX_DOWNLOAD {
                return Err(format!("the file from {host} is larger than {MAX_DOWNLOAD} bytes"));
            }
            file.flush().map_err(|e| format!("{}: {e}", tmp.display()))?;
            drop(file);
            std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
    }
}

impl Transport for Web {
    fn send(&self, req: &WebRequest) -> Result<WebResponse, String> {
        let host = check_target(&req.url, &self.hosts)?;
        let save = match &req.save_as {
            Some(name) => Some(self.downloads.join(safe_name(name)?)),
            None => None,
        };
        let addrs = resolve_public(&host, 443)?;
        let timeout = Duration::from_millis(req.timeout_ms.clamp(1, MAX_TIMEOUT_MS));
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .https_only(true)
            .build();
        let agent = ureq::Agent::with_parts(config, DefaultConnector::new(), Pinned(addrs));
        let mut builder = ureq::http::Request::builder().method(req.method.to_ascii_uppercase().as_str()).uri(&req.url);
        for (k, v) in &req.headers {
            builder = builder.header(k.as_str(), v.as_str());
        }
        // Serialised here so the Content-Type the client signed is the one sent.
        let body = match &req.body {
            Some(v) => serde_json::to_vec(v).map_err(|e| e.to_string())?,
            None => Vec::new(),
        };
        let request = builder.body(body).map_err(|e| format!("{host}: {e}"))?;
        // ureq's own error text can quote the URL but never the headers.
        let resp = agent.run(request).map_err(|e| format!("{host}: {e}"))?;
        let header = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_owned);
        let (status, location, retry_after) = (resp.status().as_u16(), header("location"), header("retry-after"));
        let ok = resp.status().is_success();
        let mut reader = resp.into_body().into_with_config().limit(MAX_DOWNLOAD + 1).reader();

        if let (Some(path), true) = (save, ok) {
            self.save(&mut reader, &path, &host)?;
            return Ok(WebResponse { status, location, retry_after, text: None, path: Some(path) });
        }
        let mut bytes = Vec::new();
        reader.take(MAX_TEXT + 1).read_to_end(&mut bytes).map_err(|e| format!("{host}: {e}"))?;
        if bytes.len() as u64 > MAX_TEXT {
            return Err(format!("the reply from {host} is larger than {MAX_TEXT} bytes"));
        }
        let text = Some(String::from_utf8_lossy(&bytes).into_owned());
        Ok(WebResponse { status, location, retry_after, text, path: None })
    }
}
