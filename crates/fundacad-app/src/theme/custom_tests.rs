use super::*;
use crate::theme::Rgb;

fn ok(text: &str, file: &str, taken: &[String]) -> (Custom, String) {
    parse(text, file, taken).expect("a theme")
}

#[test]
fn a_flat_or_wrapped_palette_keeps_only_the_tokens_it_knows() {
    let (c, _) = ok(
        r##"{"--BG": " #141414 ", "--accent": "rgb(240, 152, 45)", "--panel": "nope", "--made-up": "#fff"}"##,
        "warm.json",
        &[],
    );
    assert_eq!((c.id.as_str(), c.label.as_str(), c.mode), ("custom-warm", "warm", Mode::Dark));
    assert_eq!(c.palette.bg, Rgb::hex(0x141414));
    assert_eq!(c.palette.accent, Rgb::hex(0xf0982d));
    assert_eq!(c.palette.panel, NOIR.panel);
    let (w, _) = ok(r##"{"label": "Paper", "mode": "light", "palette": {"--bg": "#fafafa"}}"##, "x.json", &[]);
    assert_eq!((w.id.as_str(), w.label.as_str(), w.mode), ("custom-paper", "Paper", Mode::Light));
}

#[test]
fn a_bad_file_says_why() {
    assert_eq!(parse("{nope", "a.json", &[]).unwrap_err(), Problem::InvalidJson);
    assert_eq!(parse("[1, 2]", "a.json", &[]).unwrap_err(), Problem::NotTheme);
    assert_eq!(parse(r#"{"--bg": 3, "--accent": "blue-ish"}"#, "a.json", &[]).unwrap_err(), Problem::NoColours);
    let full: Vec<String> = (0..MAX).map(|i| format!("custom-{i}")).collect();
    assert_eq!(parse(r##"{"--bg": "#000"}"##, "a.json", &full).unwrap_err(), Problem::Full);
}

#[test]
fn ids_are_slugs_numbered_past_what_is_taken() {
    assert_eq!(unique_id("My  Theme!", &[]), "custom-my-theme");
    assert_eq!(unique_id("***", &[]), "custom-theme");
    let taken = vec!["custom-a".to_string(), "custom-a-2".to_string()];
    assert_eq!(unique_id("A", &taken), "custom-a-3");
}

#[test]
fn a_stored_theme_reads_back_the_same() {
    let (c, stored) = ok(r##"{"name": "Ember", "--accent": "#f0982d"}"##, "ignored.json", &[]);
    assert_eq!(read_stored(&c.id, &stored), Some(c.clone()));
    assert_eq!(read_stored("custom-x", r#"{"label": "X", "palette": {}}"#), None);

    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-themes", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    store_in(&dir, &c.id, &stored).unwrap();
    std::fs::write(dir.join("broken.json"), "{").unwrap();
    assert_eq!(load_from(&dir), vec![c.clone()]);
    remove_from(&dir, &c.id).unwrap();
    remove_from(&dir, &c.id).unwrap();
    assert!(load_from(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_id_never_shadows_a_shipped_theme_or_a_stored_file_in_another_case() {
    assert_eq!(unique_id("A", &["Custom-A".to_string()]), "custom-a-2");
    assert!(reserved(SYSTEM_ID) && reserved("Dracula") && !reserved("custom-dracula"));

    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-reserved-themes", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_, stored) = ok(r##"{"name": "Ember", "--accent": "#f0982d"}"##, "e.json", &[]);
    store_in(&dir, "dracula", &stored).unwrap();
    store_in(&dir, SYSTEM_ID, &stored).unwrap();
    std::fs::write(dir.join("custom-huge.json"), " ".repeat(MAX_BYTES as usize + 1) + &stored).unwrap();
    store_in(&dir, "custom-ember", &stored).unwrap();
    let ids: Vec<String> = load_from(&dir).into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["custom-ember"]);
    let _ = std::fs::remove_dir_all(&dir);
}
