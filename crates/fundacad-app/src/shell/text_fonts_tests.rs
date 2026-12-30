use serde_json::json;

use super::*;
use crate::inspector;

fn fonts() -> Fonts {
    let styles = [("Bold Only", vec!["bold"]), ("Two", vec!["regular", "italic"])];
    Fonts {
        families: styles.iter().map(|(f, _)| f.to_string()).collect(),
        styles: styles.iter().map(|(f, s)| (f.to_string(), s.iter().map(|s| s.to_string()).collect())).collect(),
    }
}

fn options(f: Value, field: &str) -> Vec<String> {
    let doc = json!({"features": [f]});
    let mut r = inspector::rows(doc.as_object().unwrap(), "t", &[]);
    rows(&mut r, &fonts());
    let row = r.into_iter().find_map(|r| match r {
        Row::Choice(c) if c.field == field => Some(c),
        _ => None,
    });
    row.unwrap().options.into_iter().map(|o| o.value).collect()
}

#[test]
fn a_text_offers_the_fonts_here_and_the_styles_its_font_has() {
    let f = json!({"id": "t", "type": "textOnFace", "text": "A", "font": "Two", "style": "bold"});
    assert_eq!(options(f.clone(), "font"), ["", "Bold Only", "Two"]);
    assert_eq!(options(f, "style"), ["regular", "bold", "italic"], "what the text has stays to be seen");

    let gone = json!({"id": "t", "type": "textOnFace", "text": "A", "font": "Gone"});
    assert_eq!(options(gone, "font"), ["", "Bold Only", "Two", "Gone"]);
    assert_eq!(options(json!({"id": "t", "type": "textOnFace", "text": "A"}), "style").len(), 4);
}

#[test]
fn the_style_chip_skips_what_the_font_has_not() {
    let next = |font: &str, style: &str| next_style(&json!({"font": font, "style": style}), &fonts());
    assert_eq!(next("Two", "regular"), Some("italic"));
    assert_eq!(next("Two", "italic"), Some("regular"));
    assert_eq!(next("Bold Only", "bold"), None);
    assert_eq!(next("Bold Only", "regular"), Some("bold"));
    assert_eq!(next_style(&json!({}), &fonts()), Some("bold"));
}

#[test]
fn the_default_font_leaves_the_field_out() {
    let doc = json!({"features": [{"id": "t", "type": "textOnFace", "text": "A", "font": "Two"}]});
    let mut d = doc.as_object().unwrap().clone();
    inspector::set_option(&mut d, "t", "font", &json!("")).unwrap();
    assert_eq!(d["features"][0].get("font"), None);
    inspector::set_option(&mut d, "t", "font", &json!("Bold Only")).unwrap();
    assert_eq!(d["features"][0]["font"], "Bold Only");
}
