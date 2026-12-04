//! The window side of Node Bodies: presses, drags and clicks in the view while its tool runs place, pick, link and
//! move nodes as the app's own node tool does, and the view draws the nodes and their chains.

#[cfg(target_arch = "wasm32")]
wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

// The node rules and press machine; the app's tests include them too, to hold the wasm to them.
#[allow(dead_code)]
pub mod form;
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
            host::command_register(tool::COMMAND, "tool.nodeBody").map_err(|e| format!("{e:?}"))?;
            host::view_register(form::TYPE, true).map_err(|e| format!("{e:?}"))
        }

        fn render(surface: String) -> String {
            match surface.as_str() {
                tool::PANEL => TOOL.with_borrow(|t| t.panel().to_string()),
                _ => String::new(),
            }
        }

        fn on_event(e: Event) {
            let u = match e {
                Event::Ui(u) => u,
                Event::Command(c) if c == tool::COMMAND => {
                    if let Err(e) = host::tool_start(form::TYPE) {
                        host::log(&format!("the node body tool did not start: {e:?}"));
                    }
                    return;
                }
                _ => return,
            };
            let a = match u.surface.as_str() {
                "view" => TOOL.with_borrow_mut(|t| t.on_view(&u.value)),
                tool::PANEL => {
                    let doc = host::doc_read().ok();
                    TOOL.with_borrow_mut(|t| t.on_panel(&u.node, &u.action, &u.value, doc.as_deref()))
                }
                _ => return,
            };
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
            if let Some(p) = a.popup {
                if let Err(e) = host::view_popup(p.as_deref()) {
                    host::log(&format!("the values are not shown: {e:?}"));
                }
            }
            match a.panel {
                Some(true) => {
                    if let Err(e) = host::panel_open(tool::PANEL) {
                        host::log(&format!("the node list is not shown: {e:?}"));
                    }
                }
                Some(false) => host::panel_close(tool::PANEL),
                None if a.invalidate => host::invalidate(tool::PANEL),
                None => {}
            }
        }

        fn deactivate() {}
    }

    export!(Organic);
}
