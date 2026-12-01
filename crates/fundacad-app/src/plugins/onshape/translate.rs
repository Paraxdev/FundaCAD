//! Which part studios a link names, their STEP translation and its polling, about one request a second at most as
//! Onshape asks.

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;

use std::path::PathBuf;

use serde_json::{json, Value};

use super::client::{Client, Error};
use super::url::{Link, Wvm};

const DELAYS: [u64; 4] = [1000, 2000, 3000, 5000];
pub const POLL_TIMEOUT_MS: u64 = 600_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Studio {
    pub base: String,
    pub did: String,
    pub wvm: Wvm,
    pub wvmid: String,
    pub eid: String,
    pub name: String,
}

impl Studio {
    pub fn link(&self) -> Link {
        Link {
            base: self.base.clone(),
            did: self.did.clone(),
            wvm: Some((self.wvm, self.wvmid.clone())),
            eid: Some(self.eid.clone()),
        }
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Waits for a translation, ending with the id of the file it made. `now` is milliseconds on any steady clock.
pub fn poll_translation(
    get: &dyn Fn(&str) -> Result<Value, Error>,
    first: Value,
    sleep: &dyn Fn(u64) -> Result<(), Error>,
    now: &dyn Fn() -> u64,
    timeout_ms: u64,
) -> Result<String, Error> {
    let start = now();
    let id = str_of(&first, "id").to_owned();
    let mut t = first;
    for i in 0.. {
        match str_of(&t, "requestState") {
            "DONE" => {
                let file = t.pointer("/resultExternalDataIds/0").and_then(Value::as_str);
                return file.map(str::to_owned).ok_or(Error::NoFile);
            }
            "FAILED" => return Err(Error::ExportFailed(str_of(&t, "failureReason").to_owned())),
            _ => {}
        }
        if now().saturating_sub(start) > timeout_ms {
            return Err(Error::ExportTimeout((timeout_ms as f64 / 60_000.).round() as u64));
        }
        sleep(DELAYS[i.min(DELAYS.len() - 1)])?;
        t = get(&id)?;
    }
    unreachable!()
}

/// The part studios a link names: its own element, or every one in the document.
pub fn studios_of(client: &Client, link: &Link) -> Result<Vec<Studio>, Error> {
    let (wvm, wvmid) = match &link.wvm {
        Some((k, id)) => (*k, id.clone()),
        None => {
            let doc = client.json("GET", &format!("{}/api/documents/{}", link.base, link.did), None)?;
            let id = doc.pointer("/defaultWorkspace/id").and_then(Value::as_str).filter(|s| !s.is_empty());
            (Wvm::W, id.ok_or(Error::NoWorkspace)?.to_owned())
        }
    };
    let url = format!("{}/api/documents/d/{}/{}/{wvmid}/elements", link.base, link.did, wvm.as_str());
    let elements = client.json("GET", &url, None)?;
    let elements = elements.as_array().cloned().unwrap_or_default();
    let studio = |e: &Value| Studio {
        base: link.base.clone(),
        did: link.did.clone(),
        wvm,
        wvmid: wvmid.clone(),
        eid: str_of(e, "id").to_owned(),
        name: str_of(e, "name").to_owned(),
    };
    if let Some(eid) = &link.eid {
        let e = elements.iter().find(|e| str_of(e, "id") == eid).ok_or(Error::TabGone)?;
        return match str_of(e, "elementType") {
            "PARTSTUDIO" => Ok(vec![studio(e)]),
            "ASSEMBLY" => Err(Error::Assembly(str_of(e, "name").to_owned())),
            _ => Err(Error::NotStudio(str_of(e, "name").to_owned())),
        };
    }
    let all: Vec<Studio> = elements.iter().filter(|e| str_of(e, "elementType") == "PARTSTUDIO").map(studio).collect();
    if all.is_empty() {
        return Err(Error::NoStudio);
    }
    Ok(all)
}

/// A file name the downloads folder accepts.
pub fn download_name(name: &str) -> String {
    let (mut base, mut run) = (String::new(), false);
    for c in name.chars() {
        let ok = c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if ok {
            base.push(c);
        } else if !run {
            base.push('_');
        }
        run = !ok;
    }
    let base: String = base.trim_start_matches(|c: char| !c.is_ascii_alphanumeric()).chars().take(90).collect();
    format!("{}.step", if base.is_empty() { "part-studio" } else { &base })
}

/// Exports one part studio as STEP and downloads it, ending with the local path.
pub fn download_step(client: &Client, s: &Studio, now: &dyn Fn() -> u64, timeout_ms: u64) -> Result<PathBuf, Error> {
    let (base, did, wvm, wvmid, eid) = (&s.base, &s.did, s.wvm.as_str(), &s.wvmid, &s.eid);
    let first = client.json(
        "POST",
        &format!("{base}/api/partstudios/d/{did}/{wvm}/{wvmid}/e/{eid}/translations"),
        Some(json!({ "formatName": "STEP", "storeInDocument": false })),
    )?;
    let get = |tid: &str| client.json("GET", &format!("{base}/api/translations/{tid}"), None);
    let xid = poll_translation(&get, first, client.sleep, now, timeout_ms)?;
    let res = client.send(
        "GET",
        &format!("{base}/api/documents/d/{did}/externaldata/{xid}"),
        None,
        Some(&download_name(&s.name)),
    )?;
    res.path.ok_or(Error::NotSaved)
}
