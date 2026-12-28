//! The app's own assets, served ahead of the kit's: the icons and the brand mark.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use gpui::{AssetSource, Result, SharedString};

#[derive(rust_embed::RustEmbed)]
#[folder = "assets"]
#[include = "icons/**/*.svg"]
#[include = "brand/*.svg"]
struct Own;

pub struct Assets;

/// Whether the app ships this file, listed once since every icon asks on every frame.
pub fn ships(path: &str) -> bool {
    static NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| Own::iter().map(Cow::into_owned).collect());
    NAMES.contains(path) || crate::plugins::icons::bytes(path).is_some()
}

/// The fonts GPUI's SVG renderer asks the asset source for by path, answered with the app's own faces, which the
/// kit does not ship, so the log no longer warns that it could not find them.
const SVG_FONTS: [(&str, &[u8]); 2] = [
    ("fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf", crate::theme::fonts::UI_REGULAR),
    ("fonts/lilex/Lilex-Regular.ttf", crate::theme::fonts::MONO_REGULAR),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, data)) = SVG_FONTS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(data)));
        }
        if let Some(data) = crate::plugins::icons::bytes(path) {
            return Ok(Some(Cow::Owned(data.to_vec())));
        }
        match Own::get(path) {
            Some(file) => Ok(Some(file.data)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names: Vec<SharedString> = Own::iter().filter(|n| n.starts_with(path)).map(Into::into).collect();
        names.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_our_icons_and_the_kits() {
        assert!(Assets.load("icons/app/extrude.svg").unwrap().is_some());
        assert!(Assets.load("brand/fundacad-mark.svg").unwrap().is_some());
        assert!(!Assets.list("icons/app/").unwrap().is_empty());
        assert!(ships("icons/app/visible.svg"));
        assert!(!ships("icons/app/no-such-icon.svg"));
    }

    #[test]
    fn the_svg_renderer_fonts_are_the_app_faces_and_other_fonts_stay_missing() {
        let load = |p: &str| Assets.load(p).map(|d| d.map(|d| d.len())).map_err(|e| e.to_string());
        let got = [
            load("fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf"),
            load("fonts/lilex/Lilex-Regular.ttf"),
            load("fonts/ibm-plex-sans/IBMPlexSans-Bold.ttf").map(|_| None),
        ];
        let (ui, mono) = (crate::theme::fonts::UI_REGULAR.len(), crate::theme::fonts::MONO_REGULAR.len());
        assert_ne!(ui, mono);
        assert_eq!(got[..2], [Ok(Some(ui)), Ok(Some(mono))]);
        assert!(got[2].is_err(), "{:?}", got[2]);
    }
}
