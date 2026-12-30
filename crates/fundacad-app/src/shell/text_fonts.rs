//! Text on Face's font and style, held to the fonts the engine found on this machine.

use serde_json::Value;

use crate::i18n;
use crate::inspector::{Choice, Row};
use crate::viewport::Fonts;

#[cfg(test)]
#[path = "text_fonts_tests.rs"]
mod tests;

pub(super) const FONT: &str = "font";
pub(super) const STYLES: [&str; 4] = ["regular", "bold", "italic", "bolditalic"];

/// The default font, every font found here and the text's own, and only the styles its font has.
pub(super) fn rows(out: &mut [Row], fonts: &Fonts) {
    let Some(font) = out.iter_mut().find_map(|r| match r {
        Row::Choice(c) if c.field == FONT => Some(c),
        _ => None,
    }) else {
        return;
    };
    let now = font.current.clone();
    font.options =
        crate::sketch::text::font_menu(Some(&now).filter(|n| !n.is_empty()).map(String::as_str), &fonts.families)
            .into_iter()
            .map(|f| match f {
                Some(f) => Choice { value: f.clone(), label: f },
                None => Choice { value: String::new(), label: i18n::t("textTool.defaultFont") },
            })
            .collect();
    for r in out {
        if let Row::Choice(c) = r {
            if c.field == "style" {
                c.options.retain(|o| o.value == c.current || fonts.has(&now, &o.value));
            }
        }
    }
}

/// The style after the text's own that its font has, None when there is no other.
pub(super) fn next_style(f: &Value, fonts: &Fonts) -> Option<&'static str> {
    let text = |k: &str| f.get(k).and_then(Value::as_str);
    let now = text("style").unwrap_or("regular");
    let at = STYLES.iter().position(|s| *s == now).unwrap_or(0);
    let font = text(FONT).unwrap_or_default();
    (1..STYLES.len()).map(|i| STYLES[(at + i) % STYLES.len()]).find(|s| fonts.has(font, s))
}
