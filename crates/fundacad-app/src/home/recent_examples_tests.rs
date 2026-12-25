use super::{badge, card_when, date, edited_line, example_doc, matching_examples, opened_line, EXAMPLES};

const MIN: u64 = 60_000;
const DAY: u64 = 24 * 60 * MIN;

#[test]
fn opened_line_reads_in_words() {
    let now = 1_795_000_000_000;
    assert_eq!(opened_line(now, now - 5_000), "Opened just now");
    assert_eq!(opened_line(now, now - MIN), "Opened 1 min ago");
    assert_eq!(opened_line(now, now - 42 * MIN), "Opened 42 min ago");
    assert_eq!(opened_line(now, now - 3 * 60 * MIN), "Opened 3 h ago");
    assert_eq!(opened_line(now, now - DAY - MIN), "Opened yesterday");
    assert_eq!(opened_line(now, now - 4 * DAY), "Opened 4 days ago");
    assert_eq!(opened_line(now, now + MIN), "Opened just now");
}

#[test]
fn an_old_file_shows_its_date() {
    // 2026-11-12 10:00 UTC.
    let at = 1_794_477_600_000;
    assert_eq!(opened_line(at + 30 * DAY, at), "Opened on 12 Nov 2026");
    assert_eq!(date(0), "1 Jan 1970");
    assert_eq!(date(951_782_400_000), "29 Feb 2000");
}

#[test]
fn an_edited_line_reads_like_the_opened_one() {
    let now = 1_795_000_000_000;
    assert_eq!(edited_line(now, now - 42 * MIN), "Edited 42 min ago");
    assert_eq!(edited_line(now + 30 * DAY, now), "Edited on 18 Nov 2026");
}

#[test]
fn the_search_narrows_the_examples_by_name() {
    assert_eq!(matching_examples("").len(), EXAMPLES.len());
    let plate: Vec<&str> = matching_examples("PLATE").iter().map(|&i| EXAMPLES[i].id).collect();
    assert_eq!(plate, ["plate"]);
    assert!(matching_examples("nothing like this").is_empty());
}

#[test]
fn the_examples_follow_examples_json() {
    let listed: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../../examples/templates/examples.json")).unwrap();
    let ids: Vec<&str> = listed.iter().map(|e| e["id"].as_str().unwrap()).collect();
    let ours: Vec<&str> = EXAMPLES.iter().filter(|e| e.text.is_some()).map(|e| e.id).collect();
    assert_eq!(ours, ids);
    for (ex, json) in EXAMPLES.iter().zip(&listed) {
        assert_eq!(ex.line("name"), json["name"].as_str().unwrap());
        assert_eq!(ex.icon, json["icon"].as_str().unwrap());
    }
}

#[test]
fn every_example_reads_as_a_document() {
    for ex in EXAMPLES.iter().filter(|e| e.text.is_some()) {
        let doc = example_doc(ex).unwrap_or_else(|| panic!("{} does not read", ex.id));
        assert!(doc.get("features").is_some_and(|f| f.is_array()), "{} has no features", ex.id);
    }
}

#[test]
fn the_printer_is_a_placeholder_until_its_file_lands() {
    let printer = EXAMPLES.iter().find(|e| e.id == "printer").unwrap();
    assert!(printer.text.is_none());
    assert!(example_doc(printer).is_none());
}

#[test]
fn the_example_captions_state_what_their_files_hold() {
    let example = |id: &str| EXAMPLES.iter().find(|e| e.id == id).unwrap();
    let doc = |id: &str| serde_json::Value::Object(example_doc(example(id)).unwrap());
    let caption = |id: &str| example(id).line("caption");
    let n = |id: &str, name: &str| doc(id)["parameters"][name].as_f64().unwrap();
    let load = |id: &str| doc(id)["stress"]["loads"][0]["force"].as_f64().unwrap();

    assert_eq!(caption("wall-bracket"), format!("{} N load on an L bracket", load("wall-bracket")));
    assert_eq!(caption("pinned-lever"), format!("{} N load on a pinned lever", load("pinned-lever")));
    let [w, d, h] = ["innerWidth", "innerDepth", "innerHeight"].map(|k| n("box-with-lid", k));
    assert_eq!(caption("box-with-lid"), format!("{w} × {d} × {h} mm inside, with lid"));
    let [dia, len] = ["innerDiameter", "innerLength"].map(|k| n("capsule-holder", k));
    assert_eq!(caption("capsule-holder"), format!("⌀{dia} × {len} mm inside, screw cap"));
    let [w, d, h, hole] = ["width", "depth", "thickness", "holeDiameter"].map(|k| n("plate", k));
    assert_eq!(caption("plate"), format!("{w} × {d} × {h} mm, four {hole} mm holes"));
    let inset = format!("{} mm from the edges", n("plate", "holeInset"));
    assert!(example("plate").line("hint").contains(&inset));
    assert_eq!(caption("printer"), "Not in this build yet");
    assert_eq!(example("printer").line("hint"), "Not in this build yet");
}

#[test]
fn every_home_glyph_is_in_the_icon_pack() {
    use gpui::AssetSource as _;
    let fixed = ["plus", "open", "close", "body", "history", "search", "caretDown"];
    let missing: Vec<&str> = fixed
        .into_iter()
        .chain(EXAMPLES.iter().map(|e| e.icon))
        .filter(|g| crate::assets::Assets.load(&crate::ui::icon_path(g)).ok().flatten().is_none())
        .collect();
    assert!(missing.is_empty(), "missing icons: {missing:?}");
}

#[test]
fn the_search_row_shows_only_with_something_to_search() {
    assert!(!super::shows_tools(false, false));
    assert!(super::shows_tools(true, false));
    assert!(super::shows_tools(false, true));
}

#[test]
fn a_card_prefers_its_last_save_over_its_last_opening() {
    let now = 1_795_000_000_000;
    assert_eq!(card_when(now, Some(now - MIN), Some(now - 42 * MIN)), "Edited 42 min ago");
    assert_eq!(card_when(now, Some(now - MIN), None), "Opened 1 min ago");
    assert_eq!(card_when(now, None, None), "");
}

#[test]
fn the_open_badge_wins_over_not_found_and_unreadable() {
    assert_eq!(badge(true, true, true), Some("home.card.open"));
    assert_eq!(badge(false, true, true), Some("home.card.missing"));
    assert_eq!(badge(false, false, true), Some("home.card.unreadable"));
    assert_eq!(badge(false, false, false), None);
}

#[test]
fn an_examples_english_name_finds_it_in_another_language() {
    let german = crate::i18n::Catalog::new("de", None);
    let ids = |q: &str| super::examples_named(&german, q).iter().map(|&i| EXAMPLES[i].id).collect::<Vec<_>>();
    let name = german.text("home.example.plate.name", &[]);
    assert_ne!(name, "Plate");
    assert!(ids("plate").contains(&"plate"));
    assert!(ids(&name).contains(&"plate"));
    assert!(ids("nothing like this").is_empty());
}
