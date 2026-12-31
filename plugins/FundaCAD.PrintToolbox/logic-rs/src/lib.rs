//! The window side of the 3D Printing Toolbox. The host draws each feature's form from ui/<type>.json and the engine
//! builds it with geometry.wasm, so this offers a command per type, each starting its feature's
//! tool, and places a screw boss's posts in the view.

mod posts;

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

use std::cell::RefCell;

use fundacad::app::host;
use posts::Posts;

/// (command, its label, the feature type its tool makes). The commands keep the rail's tool ids.
pub const TOOLS: [(&str, &str, &str); 11] = [
    ("print-teardrop", "tool.teardrop", "teardropHole"),
    ("print-roof-bridge", "tool.roofBridge", "roofBridge"),
    ("print-counterbore-bridge", "tool.counterboreBridge", "counterboreBridge"),
    ("print-sacrificial-layer", "tool.sacrificialLayer", "sacrificialLayer"),
    ("print-thread-ribs", "tool.threadRibs", "threadRibs"),
    ("print-zip-tie-channel", "tool.zipTieChannel", "zipTieChannel"),
    ("print-elephant-foot-chamfer", "tool.elephantFootChamfer", "elephantFootChamfer"),
    ("print-vertical-fillet", "tool.verticalFillet", "verticalFillet"),
    ("print-lip-groove", "tool.lipGroove", "lipGroove"),
    ("print-screw-boss", "tool.screwBoss", "screwBoss"),
    ("print-snap-hook", "tool.snapHook", "snapHook"),
];

thread_local! {
    static POSTS: RefCell<Posts> = RefCell::default();
}

fn on_view(value: &str) {
    let a = POSTS.with_borrow_mut(|p| p.on_view(value));
    if a.claim {
        host::view_claim();
    }
    if let Some(f) = a.edit {
        if let Err(e) = host::tool_edit(&serde_json::Value::Object(f).to_string()) {
            host::log(&format!("the posts were not edited: {e:?}"));
        }
    }
    if let Some(o) = a.overlay {
        if let Err(e) = host::view_overlay(&o) {
            host::log(&format!("the posts are not drawn: {e:?}"));
        }
    }
}

struct Toolbox;

impl Guest for Toolbox {
    fn activate(_locale: String) -> Result<(), String> {
        TOOLS
            .iter()
            .try_for_each(|(id, label, _)| host::command_register(id, label))
            .and_then(|_| host::view_register(posts::TYPE, true))
            .map_err(|e| format!("{e:?}"))
    }

    fn render(_surface: String) -> String {
        String::new()
    }

    fn on_event(e: Event) {
        let c = match e {
            Event::Command(c) => c,
            Event::Ui(u) if u.surface == "view" => return on_view(&u.value),
            _ => return,
        };
        let Some((_, _, ty)) = TOOLS.iter().find(|t| t.0 == c) else { return };
        if let Err(e) = host::tool_start(ty) {
            host::log(&format!("the {ty} tool did not start: {e:?}"));
        }
    }

    fn deactivate() {}
}

export!(Toolbox);
