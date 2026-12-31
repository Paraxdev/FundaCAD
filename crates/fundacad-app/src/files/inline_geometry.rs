//! Old documents hold an import's shape as text inside the feature. Once opened, it moves to a geometry file beside
//! the session, FundaCAD 1's migrateInlineGeometry.

#[cfg(test)]
#[path = "inline_geometry_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::path::Path;

use fundacad_client::Doc;
use gpui::{AppContext as _, Context};
use serde_json::{json, Map, Value};

use super::Files;

fn inline(f: &Value) -> Option<Value> {
    let old = f["type"] == "import" && f["brep"].is_string() && f.get("geom").is_none_or(Value::is_null);
    old.then(|| json!({"id": f["id"], "brep": f["brep"]}))
}

/// Puts each stored shape in the place of its inline copy, a feature without one keeps the copy it builds from.
fn adopt(doc: &mut Doc, stored: &HashMap<String, String>) {
    for f in doc.get_mut("features").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(geom) = f["id"].as_str().and_then(|id| stored.get(id)) else { continue };
        if let (true, Some(f)) = (inline(f).is_some(), f.as_object_mut()) {
            f.remove("brep");
            f.insert("geom".into(), json!(geom));
        }
    }
}

fn stored(reply: &Map<String, Value>, blobs: &Path) -> HashMap<String, String> {
    for f in reply.get("failed").and_then(Value::as_array).into_iter().flatten() {
        log::warn!("the geometry of {} stays inside the document: {}", f["id"], f["message"]);
    }
    let items = reply.get("items").and_then(Value::as_array).into_iter().flatten();
    items
        .filter_map(|i| Some((i["id"].as_str()?.to_owned(), i["geom"].as_str()?.to_owned())))
        .filter(|(_, geom)| blobs.join(format!("{geom}.bbrep")).is_file())
        .collect()
}

impl Files {
    /// Moves the document's inline geometry out while it is still as it was opened. It stays inside when anything
    /// was edited in between, the next open moves it then.
    pub(super) fn store_inline_geometry(&self, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        let items: Vec<Value> = v.doc().into_iter().flat_map(crate::items::features).filter_map(inline).collect();
        let Some(link) = v.session_link(None).filter(|_| !items.is_empty()) else { return };
        let opened = (v.opened(), v.changes());
        let answer = cx.background_spawn(async move {
            let reply = link.client.request("migrateGeometry", Map::from_iter([("items".into(), items.into())]));
            reply.map(|r| stored(&r, &link.blob_dir))
        });
        cx.spawn(async move |this, cx| {
            let stored = match answer.await {
                Ok(stored) if !stored.is_empty() => stored,
                Ok(_) => return,
                Err(e) => return log::warn!("the document keeps its geometry inside: {}", e.message),
            };
            let _ = this.update(cx, |this, cx| {
                let moved = this.viewport.update(cx, |v, _| {
                    (v.opened(), v.changes()) == opened && v.rewrite_unseen(move |d| adopt(d, &stored))
                });
                if moved && this.saved.is_some() {
                    this.saved = this.viewport.read(cx).doc_for_save().map(|d| d.into_owned());
                }
            });
        })
        .detach();
    }
}
