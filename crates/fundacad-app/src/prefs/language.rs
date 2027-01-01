//! Preferences' Language card, FundaCAD 1's LanguageCard.vue: the language, and the person's own file for it with
//! what of it is in use, which lines are skipped and why.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::view::{button, row, select, wide, PrefsWindow};
use crate::files::dialog::file_dialog;
use crate::i18n::{self, t, tr, Choice as Language, FileError, PickError, SkipReason};
use crate::overlay::{self, Choice, Toast};
use crate::theme::Theme;
use crate::ui::prefs_card;
use crate::ui::tokens::*;
use crate::ui::{Control as _, PrefsCard};

#[cfg(test)]
#[path = "language_tests.rs"]
mod tests;

/// Rows of skipped lines drawn, a file for another version can have hundreds.
const SHOWN_SKIPS: usize = 50;
const SKIPS_H: f32 = 132.;

/// A row of the picker: the language, whether a machine translated it, and whether a file of the person's own adds
/// to it.
fn choice_label(c: &Language) -> String {
    match (c.own_file, c.machine) {
        (false, _) => c.native.clone(),
        (true, Some(m)) => tr!("prefs.language.machineYours", name = c.native.as_str(), machine = m),
        (true, None) => tr!("prefs.language.yours", name = c.native.as_str()),
    }
}

/// A key as the list shows it, a file can hold any.
fn shown_key(key: &str) -> String {
    let mut out: String = key.chars().filter(|c| !c.is_control()).take(60).collect();
    if out.len() < key.len() {
        out.push('\u{2026}');
    }
    out
}

fn skip_line(key: &str, reason: &SkipReason) -> String {
    let (word, arg) = match reason {
        SkipReason::UnknownKey => ("unknownKey", ""),
        SkipReason::NotText => ("notText", ""),
        SkipReason::TooLong => ("tooLong", ""),
        SkipReason::Markup => ("markup", ""),
        SkipReason::ControlCharacter => ("controlCharacter", ""),
        SkipReason::Empty => ("empty", ""),
        SkipReason::Syntax => ("syntax", ""),
        SkipReason::BadArgument(arg) => ("badArgument", arg.as_str()),
        SkipReason::Locked => ("locked", ""),
    };
    tr!(
        "prefs.language.skip",
        key = shown_key(key),
        reason = word,
        max = i18n::MAX_LINE_CHARS as i64,
        tag = "<b>",
        arg = shown_key(&format!("{{{arg}}}")),
    )
}

/// Why the file in the folder is not in use, or with `picked` why the one just picked did not take its place.
fn refused(e: &FileError, picked: bool) -> String {
    let kb = (i18n::MAX_BYTES / 1024) as i64;
    let key = |own: &'static str, other: &'static str| if picked { other } else { own };
    match *e {
        FileError::TooLarge => {
            tr!(key("prefs.language.error.tooLarge", "prefs.language.error.pickedTooLarge"), kb = kb)
        }
        FileError::NotJson { line, column } => tr!(
            key("prefs.language.error.notJson", "prefs.language.error.pickedNotJson"),
            line = line as i64,
            column = column as i64,
        ),
        FileError::NotFlat => t(key("prefs.language.error.notFlat", "prefs.language.error.pickedNotFlat")),
        FileError::NotUtf8 => t("prefs.language.error.notUtf8"),
        FileError::NotRead => t(key("prefs.language.error.notRead", "prefs.language.error.unreadable")),
    }
}

pub(super) fn problem(e: &PickError) -> String {
    match e {
        PickError::BadName => t("prefs.language.error.badName"),
        PickError::Folder => t("prefs.language.error.folder"),
        PickError::File(e) => refused(e, true),
    }
}

fn native(code: &str) -> String {
    i18n::choices().into_iter().find(|c| c.code == code).map_or_else(|| code.to_owned(), |c| c.native)
}

impl PrefsWindow {
    pub(super) fn language_card(&self, t_: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let now = i18n::current();
        let choices = i18n::choices();
        let own = choices.iter().any(|c| c.own_file && c.code == now.code());
        let machine = choices.iter().any(|c| c.machine.is_some() && c.code == now.code());
        let mut langs = vec![(i18n::SYSTEM.to_string(), t("prefs.theme.system"))];
        langs.extend(choices.iter().map(|c| (c.code.clone(), choice_label(c))));
        let pick = cx.listener(|this, code: &String, _, cx| {
            this.language_error = None;
            let _ = i18n::choose(cx, code);
        });
        let language = select("prefs-language", langs, &i18n::setting(), move |code, w, cx| pick(&code, w, cx));
        // Safe mode reads none of the person's files.
        let off = i18n::languages_dir().is_none();
        let files = [
            button("language-load", t("prefs.language.load"))
                .icon("import")
                .disabled(off)
                .on_click(cx.listener(|this, _, w, cx| this.pick_language(w, cx)))
                .into_any_element(),
            button("language-reload", t("prefs.language.reload"))
                .icon("sync")
                .disabled(off)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.language_error = None;
                    i18n::reload(cx);
                }))
                .into_any_element(),
        ];
        let open = (!cfg!(any(target_os = "android", target_os = "ios"))).then(|| {
            button("language-open", t("prefs.language.open"))
                .icon("open")
                .disabled(off)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.language_error = i18n::open_languages_dir(cx).err().map(|e| problem(&e));
                    cx.notify();
                }))
                .into_any_element()
        });
        let remove = own.then(|| {
            button("language-remove", t("prefs.language.remove"))
                .icon("trash")
                .variant(crate::ui::button::Variant::Danger)
                .on_click(cx.listener(|this, _, w, cx| this.ask_remove_language(w, cx)))
                .into_any_element()
        });
        let hint = if off { "prefs.language.safeMode" } else { "prefs.language.fileHint" };
        let card = PrefsCard::new("pc-language", t("prefs.language.title"))
            .control(language)
            .when(machine, |c| c.hint(t("prefs.language.hint")))
            .child(row(files.into_iter().chain(open).chain(remove)))
            .child(prefs_card::hint(t_, t(hint)));
        let card = match now.status() {
            None => card,
            Some(s) if s.error.is_some() => {
                card.children(s.error.as_ref().map(|e| prefs_card::error(t_, refused(e, false))))
            }
            Some(s) => {
                let card = card.child(prefs_card::hint(t_, tr!("prefs.language.inUse", n = s.lines as i64)));
                card.when(!s.skipped.is_empty(), |c| c.child(skipped(t_, &s.skipped)))
            }
        };
        wide(card.children(self.language_error.clone().map(|e| prefs_card::error(t_, e))))
    }

    fn pick_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.language_error = None;
        cx.notify();
        let dialog = file_dialog(window)
            .set_title(t("prefs.language.title"))
            .add_filter(t("prefs.language.title"), &["json", "txt"]);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = dialog.pick_file().await else { return };
            let read = i18n::read_picked(picked.path());
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(file) => this.load_language(file, window, cx),
                Err(e) => {
                    this.language_error = Some(problem(&e));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Asks before a file takes the place of the one there is.
    pub(super) fn load_language(&mut self, file: i18n::Picked, window: &mut Window, cx: &mut Context<Self>) {
        if !file.replaces {
            return self.store_language(file, cx);
        }
        let choices = vec![
            Choice::danger(t("prefs.language.replace")).icon("import").hint(t("prefs.language.replaceBody")),
            Choice::plain(t("common.cancel")),
        ];
        let answer =
            overlay::confirm(window, cx, tr!("prefs.language.replaceTitle", name = native(&file.code)), choices);
        cx.spawn_in(window, async move |this, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = this.update(cx, |this, cx| this.store_language(file, cx));
            }
        })
        .detach();
    }

    fn store_language(&mut self, file: i18n::Picked, cx: &mut Context<Self>) {
        self.language_error = i18n::load(cx, &file).err().map(|e| problem(&e));
        cx.notify();
    }

    fn ask_remove_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.language_error = None;
        cx.notify();
        let code = i18n::language();
        let choices = vec![
            Choice::danger(t("prefs.language.remove")).icon("trash").hint(t("prefs.language.removeBody")),
            Choice::plain(t("common.cancel")),
        ];
        let name = native(&code);
        let answer = overlay::confirm(window, cx, tr!("prefs.language.removeTitle", name = name.as_str()), choices);
        cx.spawn_in(window, async move |this, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = this.update(cx, |this, cx| {
                    match i18n::remove(cx, &code) {
                        Ok(()) => overlay::toast(cx, Toast::info(tr!("prefs.language.removed", name = name.as_str()))),
                        Err(e) => this.language_error = Some(problem(&e)),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

fn skipped(t_: &Theme, lines: &[(String, SkipReason)]) -> Div {
    let more = lines.len().saturating_sub(SHOWN_SKIPS);
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(prefs_card::hint(t_, tr!("prefs.language.skipped", n = lines.len() as i64)))
        .child(
            div()
                .id("language-skipped")
                .max_h(px(SKIPS_H))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .py(px(S_1))
                .px(px(S_2))
                .rounded(px(R_MD))
                .squircle()
                .bg(t_.raised)
                .children(lines.iter().take(SHOWN_SKIPS).map(|(k, r)| prefs_card::hint(t_, skip_line(k, r))))
                .when(more > 0, |d| d.child(prefs_card::hint(t_, tr!("prefs.language.more", n = more as i64)))),
        )
}
