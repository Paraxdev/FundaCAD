//! The user's rule: no walls of text in the UI, one short plain line, readable for non native speakers. A line over
//! [`MAX_CHARS`] or [`MAX_SENTENCES`] fails here. The old ones are counted in [`LIMIT`]; shortening one lowers it.

const MAX_CHARS: usize = 140;
const MAX_SENTENCES: usize = 2;
const LIMIT: usize = 217;

fn sentences(s: &str) -> usize {
    let b = s.trim().as_bytes();
    let ends = b.windows(2).filter(|w| matches!(w[0], b'.' | b'!' | b'?') && w[1] == b' ').count();
    ends + usize::from(!b.is_empty())
}

fn wordy(s: &str) -> bool {
    s.chars().count() > MAX_CHARS || sentences(s) > MAX_SENTENCES
}

#[test]
fn ui_text_stays_short() {
    let en: serde_json::Map<String, serde_json::Value> = serde_json::from_str(include_str!("locales/en.json")).unwrap();
    let mut long: Vec<_> =
        en.iter().filter_map(|(k, v)| v.as_str().filter(|s| wordy(s)).map(|s| (s.chars().count(), k))).collect();
    long.sort();
    assert!(
        long.len() <= LIMIT,
        "{} UI lines are over {MAX_CHARS} characters or {MAX_SENTENCES} sentences, the limit is {LIMIT}. \
         Write one short plain line instead. Longest: {:?}",
        long.len(),
        long.iter().rev().take(5).collect::<Vec<_>>()
    );
}

#[test]
fn sentences_count_like_a_reader() {
    assert_eq!(sentences("Opened in Orca."), 1);
    assert_eq!(sentences("Saved. Reload from disk in Orca."), 2);
    assert_eq!(sentences("Use v1.2 here"), 1);
    assert!(wordy("One. Two. Three."));
}
