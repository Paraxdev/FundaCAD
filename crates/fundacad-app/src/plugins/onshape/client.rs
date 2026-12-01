//! Signed requests to Onshape through a transport, a new signature for each 307 hop, waiting on 429.

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

use std::path::PathBuf;

use serde_json::Value;

use super::sign;
use super::url::is_onshape_host;

#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    pub access: String,
    pub secret: String,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(..)")
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct WebRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Value>,
    /// Stream the reply into this plugin's downloads under this name.
    pub save_as: Option<String>,
    pub timeout_ms: u64,
}

/// The Authorization header holds the access key and a signature, so it never prints.
impl std::fmt::Debug for WebRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), if k.eq_ignore_ascii_case("authorization") { "(hidden)" } else { v.as_str() }))
            .collect();
        f.debug_struct("WebRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body", &self.body)
            .field("save_as", &self.save_as)
            .field("timeout_ms", &self.timeout_ms)
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebResponse {
    pub status: u16,
    pub location: Option<String>,
    pub retry_after: Option<String>,
    pub text: Option<String>,
    pub path: Option<PathBuf>,
}

pub trait Transport {
    fn send(&self, req: &WebRequest) -> Result<WebResponse, String>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Cancelled,
    /// The transport's own words, from the native side as FundaCAD 1's were.
    Transport(String),
    OffHost(String),
    Redirects,
    RateLimited,
    KeysRefused,
    NotFound,
    Status(u16, String),
    NotJson,
    NoWorkspace,
    TabGone,
    Assembly(String),
    NotStudio(String),
    NoStudio,
    NoFile,
    ExportFailed(String),
    ExportTimeout(u64),
    NotSaved,
}

impl Error {
    pub fn text(&self) -> String {
        use crate::i18n::{t, tr};
        match self {
            Error::Cancelled => t("onshape.error.cancelled"),
            Error::Transport(why) => why.clone(),
            Error::OffHost(host) => tr!("onshape.error.offHost", host = host),
            Error::Redirects => t("onshape.error.redirects"),
            Error::RateLimited => t("onshape.error.rateLimited"),
            Error::KeysRefused => t("onshape.error.keysRefused"),
            Error::NotFound => t("onshape.error.notFound"),
            Error::Status(code, reason) => {
                let code = code.to_string();
                if reason.is_empty() {
                    tr!("onshape.error.status", code = code)
                } else {
                    tr!("onshape.error.statusWhy", code = code, reason = reason)
                }
            }
            Error::NotJson => t("onshape.error.notJson"),
            Error::NoWorkspace => t("onshape.error.noWorkspace"),
            Error::TabGone => t("onshape.error.tabGone"),
            Error::Assembly(name) => tr!("onshape.error.assembly", name = name),
            Error::NotStudio(name) => tr!("onshape.error.notStudio", name = name),
            Error::NoStudio => t("onshape.error.noStudio"),
            Error::NoFile => t("onshape.error.noFile"),
            Error::ExportFailed(why) => {
                let why = if why.is_empty() { t("onshape.error.noReason") } else { why.clone() };
                tr!("onshape.error.exportFailed", reason = why)
            }
            Error::ExportTimeout(min) => tr!("onshape.error.exportTimeout", n = *min as i64),
            Error::NotSaved => t("onshape.error.notSaved"),
        }
    }
}

const MAX_HOPS: u32 = 3;
const MAX_RETRIES: u32 = 5;
const JSON_TIMEOUT_MS: u64 = 60_000;
const DOWNLOAD_TIMEOUT_MS: u64 = 600_000;

fn reason_of(res: &WebResponse) -> String {
    let msg = res
        .text
        .as_deref()
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
        .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default();
    msg.chars().take(200).collect()
}

/// `location` against `base`, as a browser resolves a Location header.
pub fn join_location(base: &str, location: &str) -> String {
    if location.contains("://") {
        return location.to_owned();
    }
    let origin_end = base.find("://").map_or(0, |i| i + 3);
    let host_end = base[origin_end..].find('/').map_or(base.len(), |i| origin_end + i);
    if let Some(rest) = location.strip_prefix("//") {
        return format!("{}{rest}", &base[..origin_end]);
    }
    if location.starts_with('/') {
        return format!("{}{location}", &base[..host_end]);
    }
    let path = &base[host_end..];
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let dir = path.rfind('/').map_or("/", |i| &path[..=i]);
    format!("{}{dir}{location}", &base[..host_end])
}

pub fn host_of(url: &str) -> &str {
    let rest = url.find("://").map_or(url, |i| &url[i + 3..]);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

pub struct Client<'a> {
    pub transport: &'a dyn Transport,
    pub keys: &'a Keys,
    /// Waits, or says the import was cancelled.
    pub sleep: &'a dyn Fn(u64) -> Result<(), Error>,
}

impl Client<'_> {
    pub fn send(
        &self,
        method: &str,
        url: &str,
        body: Option<Value>,
        save_as: Option<&str>,
    ) -> Result<WebResponse, Error> {
        let mut url = url.to_owned();
        let (mut hops, mut retries) = (0, 0);
        loop {
            let host = host_of(&url);
            if !is_onshape_host(host) {
                return Err(Error::OffHost(host.to_owned()));
            }
            // The reference client signs every request as JSON, GETs included.
            let mut headers =
                sign::sign(method, &url, "application/json", self.keys, &sign::now_date(), &sign::make_nonce());
            let accept =
                if save_as.is_some() { "application/octet-stream" } else { "application/json;charset=UTF-8; qs=0.09" };
            headers.push(("Accept".into(), accept.into()));
            let req = WebRequest {
                method: method.to_owned(),
                url: url.clone(),
                headers,
                body: body.clone(),
                save_as: save_as.map(str::to_owned),
                timeout_ms: if save_as.is_some() { DOWNLOAD_TIMEOUT_MS } else { JSON_TIMEOUT_MS },
            };
            let res = self.transport.send(&req).map_err(Error::Transport)?;
            match res.status {
                307 | 308 => {
                    hops += 1;
                    let Some(loc) = res.location.as_deref().filter(|_| hops <= MAX_HOPS) else {
                        return Err(Error::Redirects);
                    };
                    url = join_location(&url, loc);
                }
                429 => {
                    retries += 1;
                    if retries > MAX_RETRIES {
                        return Err(Error::RateLimited);
                    }
                    let secs = res.retry_after.as_deref().and_then(|s| s.trim().parse::<f64>().ok());
                    let secs = secs.filter(|s| s.is_finite() && *s > 0.).unwrap_or(2.).min(60.);
                    (self.sleep)((secs * 1000.) as u64)?;
                }
                401 | 403 => return Err(Error::KeysRefused),
                404 => return Err(Error::NotFound),
                200..=299 => return Ok(res),
                s => return Err(Error::Status(s, reason_of(&res))),
            }
        }
    }

    pub fn json(&self, method: &str, url: &str, body: Option<Value>) -> Result<Value, Error> {
        let res = self.send(method, url, body, None)?;
        serde_json::from_str(res.text.as_deref().unwrap_or_default()).map_err(|_| Error::NotJson)
    }
}
