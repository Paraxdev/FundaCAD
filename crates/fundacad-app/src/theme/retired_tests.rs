use super::*;
use crate::theme::{palette, shortfall, Mode, Rgb};

#[test]
fn a_noir_tint_becomes_noir_with_its_accent() {
    for (id, accent) in TINTS {
        assert_eq!(moved(id, None), Some(Moved { choice: NOIR_ID.into(), accent: Some(accent) }));
    }
    for kept in palette::SHIPPED.iter().map(|s| s.id).chain(["system", "custom-ember", ""]) {
        assert_eq!(moved(kept, None), None, "{kept}");
    }
}

#[test]
fn a_whole_palette_becomes_a_theme_file_and_without_a_folder_the_nearest_theme() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-retired", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (old, id, mode, bg) in [
        ("dracula", "custom-dracula", Mode::Dark, 0x282a36),
        ("solarized-light", "custom-solarized-light", Mode::Light, 0xfdf6e3),
    ] {
        assert_eq!(moved(old, Some(&dir)), Some(Moved { choice: id.into(), accent: None }));
        let theme = custom::load_from(&dir).into_iter().find(|c| c.id == id).expect("the file was stored");
        assert_eq!((theme.mode, theme.palette.bg), (mode, Rgb::hex(bg)));
        assert_eq!(shortfall::of(&theme.palette), [], "{old}");

        let bare = moved(old, None).expect("it still moves");
        let nearest = palette::shipped(&bare.choice).expect("a shipped theme");
        assert_eq!((nearest.mode, bare.accent), (mode, Some(theme.palette.accent.number())));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
