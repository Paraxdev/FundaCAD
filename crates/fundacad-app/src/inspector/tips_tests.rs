use super::{option, row};
use crate::i18n::t;
use crate::inspector::options::{choice_fields, ChoiceField};

/// Options whose word is the whole of it: sizes, alignment, and a drive or path the document names.
fn plain(ty: &str, c: &ChoiceField) -> bool {
    matches!((ty, c.field), ("hole", "size") | ("textOnFace", "align" | "style")) || c.options.len() < 2
}

#[test]
fn every_option_of_a_built_in_feature_is_explained_in_words() {
    let types = [
        "boolean",
        "extrude",
        "revolve",
        "thread",
        "emboss",
        "textOnFace",
        "rib",
        "loft",
        "sweep",
        "pipe",
        "thicken",
        "mirror",
        "split",
        "draft",
        "patternLinear",
        "patternCircular",
        "patternPath",
        "press-pull",
        "fillet",
        "chamfer",
        "hole",
    ];
    for ty in types {
        let fields = choice_fields(ty);
        assert!(!fields.is_empty(), "{ty}");
        for c in fields {
            if let Some(key) = row(ty, c.field) {
                assert_ne!(t(key), key);
            }
            for (value, _) in c.options.iter().filter(|_| !plain(ty, c)) {
                let key = option(ty, c.field, value).unwrap_or_else(|| panic!("{ty} {} {value}", c.field));
                assert_ne!(t(key), key);
            }
        }
    }
}

#[test]
fn the_same_word_is_explained_by_its_feature() {
    assert_ne!(option("boolean", "operation", "intersect"), option("extrude", "operation", "intersect"));
    assert_ne!(option("hole", "fit", "normal"), option("press-pull", "direction", "normal"));
    assert_eq!(option("extrude", "endType", "upToFace"), option("extrude", "endType2", "upToFace"));
    assert_eq!(option("extrude", "startPoint", "a-datum"), None, "a name of the document stands for itself");
}
