use super::*;

#[test]
fn a_message_goes_in_as_its_line_and_never_with_the_name_it_held() {
    let filled = crate::i18n::tr!("files.openFailed", name = "Secret rib.funda", error = "ACME is not a number");
    told(log::Level::Error, &filled);
    told(log::Level::Info, "Secret rib and nothing the app would say");
    let lines = lines(&[]);
    assert!(lines[0].contains("told [ERROR] files.openFailed: "), "{lines:?}");
    assert!(lines[0].contains("{name}"), "{lines:?}");
    assert!(lines[1].ends_with("told [INFO] a message with no line of its own"), "{lines:?}");
    assert!(!lines.concat().contains("Secret") && !lines.concat().contains("ACME"), "{lines:?}");
}

#[test]
fn a_message_in_another_language_reads_as_its_english_line() {
    crate::i18n::speak("de");
    told(log::Level::Error, &crate::i18n::tr!("files.openFailed", name = "x", error = "y"));
    let english = crate::i18n::english("files.openFailed", &[("name", "{name}".into()), ("error", "{error}".into())]);
    assert!(lines(&[])[0].contains(&english), "{:?}", lines(&[]));
}

#[test]
fn files_give_their_type_alone_and_only_the_last_thirty_actions_stay() {
    file("opened", Path::new("D:/Kunden/Meier/Bracket v1.STEP"));
    file("saved", Path::new("D:/Kunden/Meier/Bracket v1.for the Meier job"));
    let named = lines(&[]);
    assert!(named[0].ends_with("opened a file of type step"), "{named:?}");
    assert!(named[1].ends_with("saved a file"), "{named:?}");
    tool("extrude", "started");
    for _ in 0..4 {
        command("undo");
    }
    let kept = lines(&[]);
    assert!(kept[2].ends_with("tool extrude started") && kept[3].ends_with("command undo (4 times)"), "{kept:?}");
    for i in 0..MAX {
        command(&format!("c{i}"));
    }
    assert_eq!(lines(&[]).len(), MAX);
    assert!(lines(&[])[0].ends_with("command c0"));
}
