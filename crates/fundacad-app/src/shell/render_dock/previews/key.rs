//! A preview is named by what the tracer receives, so a copy or a rename of a material shares one render.

#[cfg(test)]
#[path = "key_tests.rs"]
mod tests;

use fundacad_tracer::PageMaterial;

/// Raise when the studio rig or the tracer changes how a preview looks, so every cached file is rendered again.
pub const RENDER_VERSION: u32 = 1;

// Debug float output is the shortest round trip, so equal materials always give equal text.
pub fn appearance_key(m: &PageMaterial) -> String {
    fundacad_format::container::hash_bytes(format!("{RENDER_VERSION}|{m:?}").as_bytes())
}

pub fn file_name(key: &str) -> String {
    format!("v{RENDER_VERSION}-{key}.jpg")
}

pub fn version_of(name: &str) -> Option<u32> {
    let (version, rest) = name.strip_prefix('v')?.split_once('-')?;
    rest.strip_suffix(".jpg")?;
    version.parse().ok()
}
