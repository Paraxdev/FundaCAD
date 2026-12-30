use super::{choice_label, refused, skip_line};
use crate::i18n::{Choice, FileError, SkipReason};

#[test]
fn a_skipped_line_says_why() {
    let bad = SkipReason::BadArgument("who".into());
    assert_eq!(skip_line("command.redo", &bad), "command.redo: uses {who}, which the English line does not have");
    assert_eq!(
        skip_line("command.save", &SkipReason::Markup),
        "command.save: has a tag such as <b>, tags are not allowed"
    );
    assert_eq!(skip_line("a.b", &SkipReason::TooLong), "a.b: longer than 2000 characters");
    let long = skip_line(&"k\u{7}".repeat(200), &SkipReason::UnknownKey);
    assert!(long.len() < 120 && !long.contains('\u{7}'), "{long}");
}

#[test]
fn a_refused_pick_does_not_read_as_if_the_file_in_use_were_refused() {
    let at = FileError::NotJson { line: 3, column: 7 };
    assert!(refused(&at, false).starts_with("Your language file is not valid JSON near line 3, column 7"));
    assert!(refused(&at, true).starts_with("The file you picked is not valid JSON near line 3, column 7"));
}

#[test]
fn the_picker_marks_the_languages_with_an_own_file() {
    let c = |own_file, machine| Choice { code: "de".into(), native: "Deutsch".into(), machine, own_file };
    assert_eq!(choice_label(&c(false, Some("maschinell"))), "Deutsch");
    assert_eq!(choice_label(&c(true, Some("maschinell"))), "Deutsch (maschinell, your file)");
    assert_eq!(choice_label(&c(true, None)), "Deutsch (your file)");
}
