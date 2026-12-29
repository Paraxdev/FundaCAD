//! The Freeform tool's place in the tool list, `tool_card::begin_with` opens the edit before it would ask here.

use super::{Doc, Start};
use crate::selection::Selection;

pub fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Err(crate::i18n::t("freeform.prompt.pick"))
}
