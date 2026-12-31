use super::{Prompt, Segment};

fn text(w: &str) -> Segment {
    Segment::Text(w.to_owned().into())
}

#[test]
fn every_clause_stays_words_as_fundacad_1_writes_the_line_plain() {
    let p = Prompt::parse("Click a profile · Ctrl-click adds areas · Enter · Esc");
    assert_eq!(
        p.segments,
        vec![
            text("Click a profile"),
            Segment::Sep,
            text("Ctrl-click adds areas"),
            Segment::Sep,
            text("Enter"),
            Segment::Sep,
            text("Esc")
        ]
    );
    assert_eq!(p.line(), "Click a profile · Ctrl-click adds areas · Enter · Esc");
}

#[test]
fn a_built_key_is_written_as_its_name() {
    let built = Prompt::default().text("Click an edge").key("Enter").key("Esc");
    assert_eq!(built.line(), "Click an edge · Enter · Esc");
    assert_eq!(built.line(), Prompt::parse("Click an edge · Enter · Esc").line());
}

#[test]
fn a_forced_separator_is_not_doubled() {
    let p = Prompt::default().text("Pick").sep().text("Esc");
    assert_eq!(p.line(), "Pick · Esc");
}

#[test]
fn an_empty_line_is_an_empty_prompt() {
    assert!(Prompt::parse("").is_empty());
    assert!(Prompt::parse(" · ").is_empty());
    assert_eq!(Prompt::default().line(), "");
}

#[test]
fn a_finger_reads_the_line_without_its_keys() {
    let line = |l: &str| Prompt::parse(l).without_keys().line().to_string();
    for (all, kept) in [
        ("Click a profile · Ctrl-click adds areas · Enter", "Click a profile"),
        ("Klicken Sie auf ein Profil · Ctrl+Klick fügt Bereiche hinzu · Esc", "Klicken Sie auf ein Profil"),
        ("Cliquez sur une face · Échap pour annuler", "Cliquez sur une face"),
        ("点击一个面 · 按 Esc 取消", "点击一个面"),
        ("Drag the arrow or type a value. Enter applies, Esc cancels.", "Drag the arrow or type a value."),
        ("矢印をドラッグします。Enter で適用、Esc でキャンセル。", "矢印をドラッグします。"),
        ("No face there, click a model face (Esc to cancel)", "No face there, click a model face"),
        ("那里没有面（按 Esc 取消）", "那里没有面"),
        ("Click the next point, or type a length · arrows move", "Click the next point, or type a length"),
        ("Klicken Sie auf eine Fläche · Pfeil hoch oder runter schaltet schrittweise", "Klicken Sie auf eine Fläche"),
        ("Tangent arc (A) · Click its end (2 left)", "Tangent arc · Click its end (2 left)"),
        ("Tabulate it · Altitude · Delete the face", "Tabulate it · Altitude · Delete the face"),
    ] {
        assert_eq!(line(all), kept);
    }
    assert!(Prompt::default().key("Enter").key("Esc").without_keys().is_empty());
}

#[test]
fn no_line_of_help_names_a_key_to_a_finger() {
    crate::ui::use_fingers();
    let keys = [
        "Esc",
        "Échap",
        "Enter",
        "Entrée",
        "Intro",
        "Eingabe",
        "Tab",
        "Ctrl",
        "Strg",
        "Shift",
        "Umschalt",
        "Maj",
        "Mayús",
        "Alt",
        "Del",
        "Entf",
        "Supr",
        "Suppr",
        "F6",
        "Pfeiltasten",
        "flechas mueven",
        "flèches déplacent",
        "矢印キー",
        "方向键",
        "↑",
        "↓",
    ];
    let helps = |k: &str| {
        k.starts_with("sketch.hint.")
            || k.starts_with("sketch.keys.")
            || k.starts_with("sketch.mode.")
            || k.starts_with("areaSelect.")
            || k.starts_with("viewport.edgeLen.")
            || k == "mirror.pick"
            || k.starts_with("tool.") && k.to_lowercase().contains("prompt")
    };
    let mut left = Vec::new();
    for (code, key, line) in crate::i18n::lines_for_fingers(helps) {
        let kept = Prompt::parse(&line).without_keys().line();
        let words: Vec<_> = kept.split(|c: char| !c.is_alphanumeric() && !"↑↓".contains(c)).collect();
        let named = keys.iter().find(|k| match k.is_ascii() && !k.contains(' ') || k.chars().count() < 7 {
            true => words.contains(k),
            false => kept.contains(**k),
        });
        left.extend(named.map(|k| format!("{code} {key} {k}: {kept}")));
    }
    assert!(left.is_empty(), "{left:#?}");
}

#[test]
fn a_line_a_finger_reads_in_english_is_not_cut_to_nothing_in_another_language() {
    crate::ui::use_fingers();
    let helps = |k: &str| ["tool.", "sketch.", "mirror.", "areaSelect."].iter().any(|p| k.starts_with(p));
    let read = crate::i18n::lines_for_fingers(helps).into_iter();
    let (cut, kept): (Vec<_>, Vec<_>) =
        read.filter(|(.., l)| !l.is_empty()).partition(|(.., l)| Prompt::parse(l).without_keys().is_empty());
    let said = |key: &str| kept.iter().any(|(code, k, _)| *code == "en" && *k == key);
    let lost: Vec<_> = cut.iter().filter(|(_, key, _)| said(key)).collect();
    assert!(lost.is_empty(), "{lost:#?}");
}
