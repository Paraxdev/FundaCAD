//! The window side of the 3D Printing Toolbox. The host draws each feature's form from ui/<type>.json and the engine
//! builds it with geometry.wasm, so this offers a command per type, each starting its feature's
//! tool.

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

use fundacad::app::host;

/// (command, its label, the feature type its tool makes). The commands keep the rail's tool ids.
pub const TOOLS: [(&str, &str, &str); 9] = [
    ("print-teardrop", "tool.teardrop", "teardropHole"),
    ("print-roof-bridge", "tool.roofBridge", "roofBridge"),
    ("print-counterbore-bridge", "tool.counterboreBridge", "counterboreBridge"),
    ("print-sacrificial-layer", "tool.sacrificialLayer", "sacrificialLayer"),
    ("print-thread-ribs", "tool.threadRibs", "threadRibs"),
    ("print-zip-tie-channel", "tool.zipTieChannel", "zipTieChannel"),
    ("print-elephant-foot-chamfer", "tool.elephantFootChamfer", "elephantFootChamfer"),
    ("print-vertical-fillet", "tool.verticalFillet", "verticalFillet"),
    ("print-lip-groove", "tool.lipGroove", "lipGroove"),
];

struct Toolbox;

impl Guest for Toolbox {
    fn activate(_locale: String) -> Result<(), String> {
        TOOLS.iter().try_for_each(|(id, label, _)| host::command_register(id, label).map_err(|e| format!("{e:?}")))
    }

    fn render(_surface: String) -> String {
        String::new()
    }

    fn on_event(e: Event) {
        let Event::Command(c) = e else { return };
        let Some((_, _, ty)) = TOOLS.iter().find(|t| t.0 == c) else { return };
        if let Err(e) = host::tool_start(ty) {
            host::log(&format!("the {ty} tool did not start: {e:?}"));
        }
    }

    fn deactivate() {}
}

export!(Toolbox);
