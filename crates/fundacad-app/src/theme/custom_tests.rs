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

fn css(text: &str) -> (Custom, String) {
    ok(text, "file.css", &[])
}

#[test]
fn a_css_theme_gives_its_name_its_mode_and_the_colors_it_sets() {
    let (c, stored) = css(concat!(
        "/* name: Night  Shift */\n:root {\n  color-scheme: light;\n",
        "  --BG: #101014; /* the window */\n  --accent: rgb(240, 152, 45);\n  --select: #3fa9f5\n}\n",
    ));
    assert_eq!((c.id.as_str(), c.label.as_str(), c.mode), ("custom-night-shift", "Night Shift", Mode::Light));
    assert_eq!([c.palette.bg, c.palette.accent], [Rgb::hex(0x101014), Rgb::hex(0xf0982d)]);
    assert_eq!((c.palette.select, c.palette.panel), (Some(Rgb::hex(0x3fa9f5)), LIGHT.panel));
    assert_eq!(read_stored(&c.id, &stored), Ok(c));

    let (plain, stored) = ok(":root { --bg: #fafafa; }", "Paper.css", &[]);
    assert_eq!((plain.label.as_str(), plain.mode), ("Paper", Mode::Light));
    assert_eq!(read_stored(&plain.id, &stored).expect("its name was written into it").label, "Paper");
}

#[test]
fn a_bad_line_is_named_and_refuses_the_file() {
    let bad = |body: &str| match parse(body, "a.css", &[]).unwrap_err() {
        Problem::Line(line, fault) => (line, fault),
        other => panic!("{body}: {other:?}"),
    };
    let s = str::to_string;
    for (body, line, fault) in [
        (":root {\n  --bg: #000;\n  --acent: #fff;\n}", 3, Fault::Unknown(s("--acent"))),
        (":root {\n  --bg: blueish;\n}", 2, Fault::NotColor(s("blueish"))),
        (
            ":root {\n  --bg: url(https://example.com/x.png);\n}",
            2,
            Fault::NotColor(s("url(https://example.com/x.png)")),
        ),
        (":root {\n  --bg: #000\n  --accent: #fff;\n}", 2, Fault::Semicolon(s("--bg"))),
        (":root {\n\n  hello;\n}", 3, Fault::Statement(s("hello"))),
        (":root { color-scheme: dim; }", 1, Fault::Scheme(s("dim"))),
        ("/* one\n two */\nbody { --bg: #000; }", 3, Fault::Outside(s("body { --bg: #000; }"))),
        ("@import 'x.css';\n:root { --bg: #000; }", 1, Fault::Outside(s("@import 'x.css';"))),
        ("\n:root { --bg: #000;", 2, Fault::OpenBlock),
        (":root { --bg: #000; }\n/* open", 2, Fault::OpenComment),
    ] {
        let said = Problem::Line(line, bad(body).1).message();
        assert_eq!(bad(body), (line, fault), "{body}");
        assert!(said.starts_with(&format!("Line {line}:")), "{said}");
    }
    assert_eq!(parse(":root { }", "a.css", &[]).unwrap_err(), Problem::NoColours);
    assert_eq!(parse("", "a.css", &[]).unwrap_err(), Problem::NoColours);
}

#[test]
fn an_exported_theme_reads_back_the_same() {
    for sh in palette::SHIPPED {
        let mut p = sh.palette;
        p.select = Some(Rgb::hex(0x3fa9f5));
        let text = write_css(sh.label, sh.mode, &p);
        let back = read_stored("mine", &text).unwrap_or_else(|e| panic!("{}: {}", sh.id, e.message()));
        assert_eq!((back.label.as_str(), back.mode), (sh.label, sh.mode));
        assert_eq!(write_css(&back.label, back.mode, &back.palette), text, "{}", sh.id);
        assert_eq!((back.palette.bg, back.palette.accent), (p.bg, p.accent));
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_stored_theme_reads_back_the_same_and_a_removed_one_is_gone() {
    let dir = folder("themes");
    let (c, stored) = ok(r##"{"name": "Ember", "--accent": "#f0982d"}"##, "ignored.json", &[]);
    store_in(&dir, &c.id, &stored).unwrap();
    std::fs::write(dir.join("broken.css"), "{").unwrap();
    assert_eq!(load_from(&dir), vec![c.clone()]);
    remove_from(&dir, &c.id).unwrap();
    remove_from(&dir, &c.id).unwrap();
    assert!(load_from(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fundacad_1_palette_becomes_a_css_file_once() {
    let dir = folder("themes-json");
    std::fs::create_dir_all(&dir).unwrap();
    let json = r##"{"label": "Ember", "mode": "light", "palette": {"--accent": "#f0982d", "--made-up": "#fff"}}"##;
    std::fs::write(dir.join("custom-ember.json"), json).unwrap();
    std::fs::write(dir.join("custom-broken.json"), "{").unwrap();
    let first = load_from(&dir);
    assert_eq!(
        first.iter().map(|c| (c.id.as_str(), c.label.as_str())).collect::<Vec<_>>(),
        [("custom-ember", "Ember")]
    );
    assert_eq!((first[0].mode, first[0].palette.accent), (Mode::Light, Rgb::hex(0xf0982d)));
    assert_eq!(std::fs::read_to_string(dir.join("custom-ember.json")).unwrap(), json);

    std::fs::write(dir.join("custom-ember.css"), ":root { --accent: #ff0000; }").unwrap();
    assert_eq!(load_from(&dir)[0].palette.accent, Rgb::hex(0xff0000), "an edited file is not written over");
    let mut taken = stored_ids(&dir);
    taken.sort();
    assert_eq!(taken, ["custom-broken", "custom-ember"]);

    remove_from(&dir, "custom-ember").unwrap();
    assert!(load_from(&dir).is_empty(), "the older file does not bring it back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_id_never_shadows_a_shipped_theme_or_a_stored_file_in_another_case() {
    assert_eq!(unique_id("A", &["Custom-A".to_string()]), "custom-a-2");
    assert!(reserved(SYSTEM_ID) && reserved("FundaCAD") && !reserved("custom-fundacad"));

    let dir = folder("reserved-themes");
    let (_, stored) = ok(r##"{"name": "Ember", "--accent": "#f0982d"}"##, "e.json", &[]);
    store_in(&dir, "high-contrast-dark", &stored).unwrap();
    store_in(&dir, SYSTEM_ID, &stored).unwrap();
    std::fs::write(dir.join("custom-huge.css"), " ".repeat(MAX_BYTES as usize + 1) + &stored).unwrap();
    store_in(&dir, "custom-ember", &stored).unwrap();
    let ids: Vec<String> = load_from(&dir).into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["custom-ember"]);
    let _ = std::fs::remove_dir_all(&dir);
}
