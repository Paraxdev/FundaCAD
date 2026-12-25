//! A preview is named by what the tracer receives, so a copy or a rename of a material shares one render.

#[cfg(test)]
#[path = "key_tests.rs"]
mod tests;

use fundacad_tracer::PageMaterial;

use crate::viewport::trace::studio_ball;
use crate::viewport::{pictures, shader_program};

pub use crate::viewport::trace::studio_ball::RENDER_VERSION;

// Debug float output is the shortest round trip, so equal materials always give equal text.
pub fn appearance_key(m: &PageMaterial) -> String {
    let mut m = m.clone();
    let shown = pictures::hashes(&shader_program::take_pictures(&mut m.graph));
    fundacad_format::container::hash_bytes(format!("{RENDER_VERSION}|{m:?}|{shown:?}").as_bytes())
}

const WIDE: &str = "wide-";

/// The key of the wide picture of the material `key` names.
pub fn wide(key: &str) -> String {
    format!("{WIDE}{key}")
}

/// The picture's size in pixels.
pub fn size(key: &str) -> (u32, u32) {
    if key.starts_with(WIDE) {
        studio_ball::WIDE
    } else {
        (studio_ball::SIDE, studio_ball::SIDE)
    }
}

pub fn file_name(key: &str) -> String {
    format!("v{RENDER_VERSION}-{key}.jpg")
}

pub fn version_of(name: &str) -> Option<u32> {
    let (version, rest) = name.strip_prefix('v')?.split_once('-')?;
    rest.strip_suffix(".jpg")?;
    version.parse().ok()
}
