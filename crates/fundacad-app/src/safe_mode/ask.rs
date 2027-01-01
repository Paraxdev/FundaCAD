//! The question after starts that ended badly, in the system's own dialog: it has to show when drawing the app's own
//! window is what fails.

use std::path::Path;

use super::Reason;
use crate::i18n::Catalog;
use crate::settings::Store;

const ASKING: &str = "launch-asking";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Normal,
    Reset,
    Safe,
}

/// What comes of the question. One that was closed or never showed does what the app did before it could ask: safe
/// after starts that did not finish, normal after ones that did.
pub fn settle(why: Reason, answer: Option<Answer>) -> (Option<Reason>, bool) {
    match answer {
        Some(Answer::Normal) => (None, false),
        Some(Answer::Reset) => (None, true),
        Some(Answer::Safe) => (Some(why), false),
        None => match why {
            Reason::Chosen(n) => (Some(Reason::FailedStarts(n)), false),
            _ => (None, false),
        },
    }
}

/// None when nothing was picked. A file marks the question as open, so one that ends the app itself is not asked again
/// on the next start.
pub fn ask(dir: &Path, why: Reason, show: impl FnOnce(&str, [&str; 3]) -> Option<usize>) -> Option<Answer> {
    let guard = dir.join(ASKING);
    if std::fs::remove_file(&guard).is_ok() {
        log::warn!("[safe-mode] the last question how to start was not answered, so it is not asked again");
        return None;
    }
    if let Err(e) = std::fs::write(&guard, "") {
        log::warn!("[safe-mode] {}: {e}", guard.display());
        return None;
    }
    let setting: String =
        Store::safe(Some(dir)).get(crate::i18n::SETTING).unwrap_or_else(|| crate::i18n::SYSTEM.to_owned());
    let words = Catalog::before_start(&setting);
    let body =
        [words.text(why.question(), &[("n", (why.count() as i64).into())]), words.text("safeMode.ask.body", &[])]
            .join("\n\n");
    let labels = ["safeMode.ask.normal", "safeMode.ask.reset", "safeMode.ask.safe"].map(|k| words.text(k, &[]));
    let picked = show(&body, [&labels[0], &labels[1], &labels[2]]);
    let _ = std::fs::remove_file(&guard);
    [Answer::Normal, Answer::Reset, Answer::Safe].get(picked?).copied()
}

/// Closing the dialog on Linux reads as its last button, so that one is safe mode.
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
pub fn dialog(body: &str, labels: [&str; 3]) -> Option<usize> {
    let [first, second, third] = labels.map(str::to_owned);
    let shown = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("FundaCAD")
        .set_description(body)
        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(first, second, third))
        .show();
    match shown {
        rfd::MessageDialogResult::Custom(picked) => labels.iter().position(|l| *l == picked),
        _ => None,
    }
}

/// Note: an NSAlert here would create the shared application before GPUI registers its own class for it, so another
/// process shows the question.
#[cfg(target_os = "macos")]
pub fn dialog(body: &str, labels: [&str; 3]) -> Option<usize> {
    const SCRIPT: &str = "on run argv\n\
        set b to {item 4 of argv, item 3 of argv, item 2 of argv}\n\
        display dialog (item 1 of argv) with title \"FundaCAD\" buttons b default button 3 with icon caution\n\
        return button returned of result\n\
        end run";
    let out =
        std::process::Command::new("/usr/bin/osascript").args(["-e", SCRIPT, "--", body]).args(labels).output().ok()?;
    let picked = String::from_utf8_lossy(&out.stdout);
    labels.iter().position(|l| *l == picked.trim_end())
}
