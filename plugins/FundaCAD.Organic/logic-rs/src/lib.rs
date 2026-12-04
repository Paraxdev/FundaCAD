//! The window side of Node Bodies: presses, drags and clicks in the view while its tool runs place, pick, link and
//! move nodes as the app's own node tool does, and the view draws the nodes and their chains.

#[cfg(target_arch = "wasm32")]
wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

// The app's node rules and press machine, shared so the plugin acts exactly as the compiled in tool.
#[path = "../../../../crates/fundacad-app/src/plugins/organic/form.rs"]
#[allow(dead_code)]
pub mod form;
#[path = "../../../../crates/fundacad-app/src/plugins/organic/session.rs"]
#[allow(dead_code)]
pub mod session;
pub mod tool;

#[cfg(target_arch = "wasm32")]
mod guest {
    use std::cell::RefCell;

    use super::fundacad::app::host;
    use super::tool::Tool;
    use super::*;

    thread_local! {
        static TOOL: RefCell<Tool> = RefCell::new(Tool::default());
    }

    struct Organic;

    impl Guest for Organic {
        fn activate(_locale: String) -> Result<(), String> {
            host::view_register(form::TYPE, false).map_err(|e| format!("{e:?}"))
        }

        fn render(_surface: String) -> String {
            String::new()
        }

        fn on_event(e: Event) {
            let Event::Ui(u) = e else { return };
            if u.surface != "view" {
                return;
            }
            let a = TOOL.with_borrow_mut(|t| t.on_view(&u.value));
            if a.claim {
                host::view_claim();
            }
            if let Some(f) = a.edit {
                if let Err(e) = host::tool_edit(&serde_json::Value::Object(f).to_string()) {
                    host::log(&format!("the node body was not edited: {e:?}"));
                }
            }
            if let Some(o) = a.overlay {
                if let Err(e) = host::view_overlay(&o) {
                    host::log(&format!("the nodes are not drawn: {e:?}"));
                }
            }
        }

        fn deactivate() {}
    }

    export!(Organic);
}
