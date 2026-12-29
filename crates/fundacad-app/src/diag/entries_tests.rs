use super::*;

const AT: Duration = Duration::from_millis(1500);

#[test]
fn a_full_console_drops_the_oldest_of_the_least_severe_first() {
    push(log::Level::Error, AT, "a", "the error");
    push(log::Level::Info, AT, "a", "old news");
    for i in 0..MAX - 2 {
        push(log::Level::Warn, AT, "a", &format!("warning {i}"));
    }
    push(log::Level::Error, AT, "a", "a second error");
    let kept = all();
    assert_eq!(kept.len(), MAX);
    assert_eq!(kept[0].text, "the error");
    assert!(!kept.iter().any(|e| e.text == "old news"));
    push(log::Level::Error, AT, "a", "a third error");
    assert_eq!((all().len(), all()[1].text.as_str()), (MAX, "warning 1"));
}

#[test]
fn an_entry_hides_user_names_and_is_cut_to_its_cap() {
    push(log::Level::Error, AT, "a", r"C:\Users\somebody\x.txt is gone");
    push(log::Level::Error, AT, "a", &"\u{e4}".repeat(TEXT_CAP));
    let kept = all();
    assert!(!kept[0].text.contains("somebody"), "{}", kept[0].text);
    assert!(kept[1].text.len() < TEXT_CAP + 20);
    assert_eq!(kept[0].line(), format!("   1.500 [ERROR] {}", kept[0].text));
}

#[test]
fn clearing_forgets_the_entries_but_never_reuses_an_id() {
    let first = notice(log::Level::Error, "Open failed").unwrap();
    assert_eq!(all()[0].line(), "   0.000 [ERROR] toast: Open failed");
    clear();
    assert!(all().is_empty());
    assert!(notice(log::Level::Error, "Open failed").unwrap() > first);
}
