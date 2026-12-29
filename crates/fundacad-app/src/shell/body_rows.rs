//! The rows about bodies that the view's menu and the Items tree share.

use gpui::*;

use crate::i18n;
use crate::overlay::{MenuItem, MenuRow};
use crate::viewport::import_colors::Source;
use crate::viewport::Viewport;

/// Puts the colors `bodies` came with in their files on, or takes them off. None when they came with none.
pub(super) fn import_colors(v: &Entity<Viewport>, bodies: &[String], cx: &App) -> Option<MenuRow> {
    let offer = v.read(cx).import_colors_of(bodies)?;
    let row = |key: &str, source: Option<Source>| {
        let (v, bodies) = (v.clone(), bodies.to_vec());
        MenuItem::call(i18n::t(key), move |_, cx| {
            v.update(cx, |v, cx| v.set_import_colors(&bodies, source, cx));
        })
    };
    let mut rows = Vec::new();
    if offer.differs {
        for (key, source) in
            [("items.importColors.bodies", Source::Bodies), ("items.importColors.faces", Source::Faces)]
        {
            rows.push(MenuRow::Item(row(key, Some(source))));
        }
    } else {
        rows.push(MenuRow::Item(row("render.mat.apply", Some(Source::Bodies))));
    }
    rows.push(MenuRow::Item(row("render.mat.clearSelection", None).disabled(!offer.worn)));
    Some(MenuRow::Submenu { label: i18n::t("items.importColors.title").into(), rows })
}
