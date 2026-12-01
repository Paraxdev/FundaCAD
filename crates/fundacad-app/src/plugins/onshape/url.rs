//! An Onshape link read into document, workspace or version, and element.

#[cfg(test)]
#[path = "url_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wvm {
    W,
    V,
    M,
}

impl Wvm {
    pub fn as_str(self) -> &'static str {
        match self {
            Wvm::W => "w",
            Wvm::V => "v",
            Wvm::M => "m",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Scheme and host, `https://cad.onshape.com` or a company's own host.
    pub base: String,
    pub did: String,
    pub wvm: Option<(Wvm, String)>,
    pub eid: Option<String>,
}

/// Why a link does not read, as a catalog key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadLink {
    NotALink,
    NotOnshape,
    NotADocument,
}

impl BadLink {
    pub fn key(self) -> &'static str {
        match self {
            BadLink::NotALink => "onshape.link.notALink",
            BadLink::NotOnshape => "onshape.link.notOnshape",
            BadLink::NotADocument => "onshape.link.notADocument",
        }
    }
}

/// One label under onshape.com, the rule the manifest's `.onshape.com` grants.
pub fn is_onshape_host(host: &str) -> bool {
    host.len() > ".onshape.com".len()
        && host.to_ascii_lowercase().strip_suffix(".onshape.com").is_some_and(|l| !l.is_empty() && !l.contains('.'))
}

fn is_id(s: &str) -> bool {
    s.len() == 24 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Splits `https://host/path?query#fragment`, refusing a user, password or port.
fn split_url(text: &str) -> Option<(&str, &str, &str)> {
    let colon = text.find("://")?;
    let scheme = &text[..colon];
    if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
        return None;
    }
    let rest = &text[colon + 3..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let tail = &rest[end..];
    let path_end = tail.find(['?', '#']).unwrap_or(tail.len());
    if authority.is_empty() {
        return None;
    }
    Some((scheme, authority, &tail[..path_end]))
}

pub fn parse(text: &str) -> Result<Link, BadLink> {
    let (scheme, authority, path) = split_url(text.trim()).ok_or(BadLink::NotALink)?;
    if !scheme.eq_ignore_ascii_case("https") || authority.contains(['@', ':']) || !is_onshape_host(authority) {
        return Err(BadLink::NotOnshape);
    }
    let path = path.to_ascii_lowercase();
    let path = path.strip_suffix('/').unwrap_or(&path);
    let parts: Vec<&str> = path.split('/').collect();
    let (did, rest) = match parts.as_slice() {
        ["", "documents", did, rest @ ..] if is_id(did) => (did.to_string(), rest),
        _ => return Err(BadLink::NotADocument),
    };
    let (wvm, eid) = match rest {
        [] => (None, None),
        [k, id] | [k, id, "e", _] if is_id(id) => {
            let wvm = match *k {
                "w" => Wvm::W,
                "v" => Wvm::V,
                "m" => Wvm::M,
                _ => return Err(BadLink::NotADocument),
            };
            let eid = match rest {
                [_, _, _, e] if is_id(e) => Some(e.to_string()),
                [_, _, _, _] => return Err(BadLink::NotADocument),
                _ => None,
            };
            (Some((wvm, id.to_string())), eid)
        }
        _ => return Err(BadLink::NotADocument),
    };
    Ok(Link { base: format!("https://{}", authority.to_ascii_lowercase()), did, wvm, eid })
}

/// What the import feature records as its source: the link with no query.
pub fn source_of(link: &Link) -> String {
    let mut s = format!("{}/documents/{}", link.base, link.did);
    if let Some((k, id)) = &link.wvm {
        s += &format!("/{}/{id}", k.as_str());
    }
    if let Some(e) = &link.eid {
        s += &format!("/e/{e}");
    }
    s
}
