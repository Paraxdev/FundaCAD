//! The rows about bodies that the view's menu and the Items tree share.

#[cfg(test)]
#[path = "body_rows_tests.rs"]
mod tests;

use std::collections::HashSet;

use fundacad_client::Doc;
use gpui::*;
use serde_json::Value;

use super::render_dock::{apply_material, material_picker, worn_by};
use crate::i18n;
use crate::overlay::{MenuItem, MenuRow};
use crate::viewport::import_colors::Source;
use crate::viewport::material::{self, ASSIGN_KEY, FACE_KEY};
use crate::viewport::{material_groups, Viewport};

/// More than this and the search in the library finds one faster than the menu.
const MATERIALS: usize = 24;

/// The materials the menu names itself: the ones worn here and the user's own, not the shipped library.
fn at_hand(doc: Option<&Doc>, library: Vec<Value>) -> Vec<Value> {
    let worn = |key: &str| doc.and_then(|d| d.get(key)).and_then(Value::as_object).into_iter().flat_map(|m| m.values());
    let worn: HashSet<&str> = worn(ASSIGN_KEY).chain(worn(FACE_KEY)).filter_map(Value::as_str).collect();
    let near = |m: &Value| {
        let shipped = material_groups::group_of(m).is_some_and(|g| material_groups::SHIPPED.contains(&g));
        !shipped || material::id_of(m).is_some_and(|id| worn.contains(id))
    };
    library.into_iter().filter(near).take(MATERIALS).collect()
}

/// The Material submenu: the materials at hand, the whole library, none, and clearing the faces dressed on their own.
pub(super) fn materials(v: &Entity<Viewport>, bodies: &[String], at: Point<Pixels>, cx: &App) -> MenuRow {
    let doc = v.read(cx).doc();
    let current = worn_by(doc, bodies);
    let mut rows = Vec::new();
    let put = |label: String, id: Option<String>| {
        let (v, bodies) = (v.clone(), bodies.to_vec());
        MenuItem::call(label, move |_, cx| apply_material(&v, bodies.clone(), id.clone(), cx))
    };
    for m in at_hand(doc, material::library(doc)) {
        let Some(id) = material::id_of(&m) else { continue };
        let on = current.as_deref() == Some(id);
        let mut row = put(material::name_of(&m).to_string(), Some(id.to_string())).disabled(on);
        row.checked = Some(on);
        row.swatch = material::own_finish(&m).map(|f| f.base_color);
        rows.push(MenuRow::Item(row));
    }
    let (view, on, now) = (v.clone(), bodies.to_vec(), current.clone());
    let library = MenuItem::call(format!("{}…", i18n::t("render.mat.libraryLabel")), move |window, cx| {
        let (to, on) = (view.clone(), on.clone());
        let choose = move |id: &str, cx: &mut App| apply_material(&to, on.clone(), Some(id.to_string()), cx);
        material_picker::open(&view, "", now.as_deref(), at, choose, window, cx);
    });
    rows.extend([MenuRow::Separator, MenuRow::Item(library)]);
    let bare = doc.is_none_or(|d| {
        let worn = material::Worn::new(d);
        bodies.iter().all(|b| worn.body(b).is_none())
    });
    rows.push(MenuRow::Item(put(i18n::t("items.material.none"), None).disabled(bare)));
    let dressed = doc.map_or(0, |d| material::face_material_count(d, bodies));
    if dressed > 0 {
        let (v, bodies) = (v.clone(), bodies.to_vec());
        let label = i18n::t_with("items.material.clearFaces", &[("n", dressed.into())]);
        let clear = MenuItem::call(label, move |_, cx| {
            v.update(cx, |v, cx| v.clear_face_materials(bodies.clone(), cx));
        });
        rows.extend([MenuRow::Separator, MenuRow::Item(clear)]);
    }
    let label = match bodies.len() {
        0 | 1 => i18n::t("items.material.title"),
        n => i18n::tr!("items.material.forBodies", n = n),
    };
    MenuRow::Submenu { label: label.into(), rows }
}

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
