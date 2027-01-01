//! The themes that were in the list before the accent and selection colors, and what a stored choice of one becomes.

use std::path::Path;

use super::custom;
use super::palette::{LIGHT_ID, NOIR_ID};

#[cfg(test)]
#[path = "retired_tests.rs"]
mod tests;

/// The two that were whole palettes are theme files now, with the shipped theme and accent nearest to each.
const FILES: [(&str, &str, &str, &str, u32); 2] = [
    ("dracula", "Dracula", include_str!("ready/dracula.css"), NOIR_ID, 0xbd93f9),
    ("solarized-light", "Solarized Light", include_str!("ready/solarized-light.css"), LIGHT_ID, 0x25669b),
];

/// Noir's tints were Noir with another accent.
const TINTS: [(&str, u32); 4] =
    [("noir-lavender", 0x9a9ff0), ("noir-blue", 0x3fa9f5), ("noir-red", 0xff4d6d), ("noir-orange", 0xff8a3d)];

#[derive(Debug, PartialEq)]
pub struct Moved {
    pub choice: String,
    pub accent: Option<u32>,
}

/// What a stored `choice` moves to, None while it still exists. A theme that is a file now is put into `dir`.
pub fn moved(choice: &str, dir: Option<&Path>) -> Option<Moved> {
    if let Some((_, accent)) = TINTS.into_iter().find(|(id, _)| *id == choice) {
        return Some(Moved { choice: NOIR_ID.into(), accent: Some(accent) });
    }
    let (_, label, css, nearest, accent) = FILES.into_iter().find(|(id, ..)| *id == choice)?;
    let kept = dir.and_then(|d| {
        let taken = custom::stored_ids(d);
        let id = custom::unique_id(label, &taken);
        (taken.len() < custom::MAX).then(|| custom::store_in(d, &id, css).ok())??;
        Some(id)
    });
    Some(match kept {
        Some(id) => Moved { choice: id, accent: None },
        None => Moved { choice: nearest.into(), accent: Some(accent) },
    })
}
