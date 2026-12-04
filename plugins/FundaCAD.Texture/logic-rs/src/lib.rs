//! The window side of Surface Texture. The host draws the feature form from ui/texture.json and the engine builds the
//! feature with geometry.wasm, so all this does is offer the command that starts the tool.

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

use fundacad::app::host;

pub const COMMAND: &str = "texture";
pub const FEATURE: &str = "texture";

struct Texture;

impl Guest for Texture {
    fn activate(_locale: String) -> Result<(), String> {
        host::command_register(COMMAND, "tool.texture").map_err(|e| format!("{e:?}"))
    }

    fn render(_surface: String) -> String {
        String::new()
    }

    fn on_event(e: Event) {
        if let Event::Command(c) = e {
            if c == COMMAND {
                if let Err(e) = host::tool_start(FEATURE) {
                    host::log(&format!("the texture tool did not start: {e:?}"));
                }
            }
        }
    }

    fn deactivate() {}
}

export!(Texture);
