use gpui::{px, size};

use super::escape_tests::{opened, redraw};
use super::Key;
use crate::i18n::t;

#[test]
fn add_stays_inside_the_rows_of_the_narrowest_panel() {
    let mut app = crate::shell::test_app::with_real_letters();
    let Some((_, _, cx)) = opened(&mut app) else { return };
    cx.simulate_resize(size(px(900.), px(700.)));
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        redraw(cx);
        let mut at = |name| cx.debug_bounds(name).expect(name);
        let (rows, add) = (at("params-rows"), at("params-add"));
        assert!(add.left() >= rows.left() && add.right() <= rows.right(), "{lang}: {add:?} in {rows:?}");
    }
}

#[test]
fn an_open_panel_follows_a_new_language() {
    let mut app = gpui::TestAppContext::single();
    let Some((v, panel, cx)) = opened(&mut app) else { return };
    let target = serde_json::json!({"kind": "feature", "feature": "f1", "field": "height"});
    let d1 = serde_json::json!({"expr": "12", "value": 12, "unit": "mm", "target": target});
    let add = move |d: &mut fundacad_client::Doc| {
        d["paramDefs"]["d1"] = d1.clone();
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(add, cx)).map(drop)).unwrap();
    for (lang, name, expr, label) in [("en", "name", "expression", "Height"), ("de", "Name", "Ausdruck", "Höhe")] {
        crate::i18n::speak(lang);
        redraw(cx);
        cx.update(|_, cx| {
            let p = panel.read(cx);
            let hint = |k: Key| p.fields[&k].input.read(cx).presentation().placeholder().to_string();
            assert_eq!((hint(Key::NewName), hint(Key::NewExpr)), (name.into(), expr.into()));
            let drives = p.rows.model[0].drives.clone().unwrap();
            assert!(drives.ends_with(label), "{drives}");
        });
    }
}

#[test]
fn a_label_beside_a_plus_or_save_icon_has_no_plus_of_its_own() {
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        for key in ["params.add", "extraParams.check.add", "extraParams.group.add", "extraParams.config.save"] {
            assert!(!t(key).starts_with('+'), "{lang} {key}: {}", t(key));
        }
    }
}
