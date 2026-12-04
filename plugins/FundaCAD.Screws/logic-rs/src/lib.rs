//! The window side of Fasteners: the Library panel over the standards catalogue, which inserts the chosen fastener
//! through the engine's `fastener` generator as one undo step.

#[cfg(target_arch = "wasm32")]
wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

pub mod catalogue;
pub mod library;

pub const COMMAND: &str = "fasteners";
pub const GENERATOR: &str = "fastener";
/// Where a fastener stands without a picked face, at the origin along +Z, kept in the feature as the native did.
pub const HOME: &str = r#"{"origin":[0,0,0],"zAxis":[0,0,1]}"#;
pub const CATALOGUE: [&str; 3] = ["catalogue/metric.json", "catalogue/inch.json", "catalogue/threads.json"];
const NO_DOCUMENT: &str = "no document is open";

#[cfg(target_arch = "wasm32")]
mod guest {
    use std::cell::{Cell, RefCell};

    use super::fundacad::app::host;
    use super::library::{Library, SURFACE};
    use super::*;

    thread_local! {
        static LIB: RefCell<Option<Library>> = const { RefCell::new(None) };
        static OPEN: Cell<bool> = const { Cell::new(false) };
        static PENDING: Cell<Option<u64>> = const { Cell::new(None) };
    }

    fn read(name: &str) -> Result<Vec<u8>, String> {
        host::assets_read(name).map_err(|e| format!("{name}: {e:?}"))
    }

    fn insert(l: &mut Library) {
        let spec = match l.spec() {
            Ok(s) => s,
            Err(e) => return host::notify(&e),
        };
        let at = host::selection_placement().ok().flatten().unwrap_or_else(|| HOME.to_owned());
        let name = spec.get("name").and_then(serde_json::Value::as_str).unwrap_or("Fastener").to_owned();
        match host::shape_insert(GENERATOR, &spec.to_string(), Some(&at), &name) {
            Ok(id) => {
                PENDING.set(Some(id));
                l.busy = true;
            }
            Err(e) => host::notify(&format!("{e:?}")),
        }
    }

    struct Screws;

    impl Guest for Screws {
        fn activate(_locale: String) -> Result<(), String> {
            let [m, i, t] = CATALOGUE;
            let cat = super::catalogue::Catalogue::read(&read(m)?, &read(i)?, &read(t)?)?;
            LIB.set(Some(Library::new(cat)));
            host::command_register(COMMAND, "panel.title").map_err(|e| format!("{e:?}"))
        }

        fn render(surface: String) -> String {
            if surface != SURFACE {
                return String::new();
            }
            LIB.with_borrow(|l| l.as_ref().map(|l| l.tree().to_string()).unwrap_or_default())
        }

        fn on_event(e: Event) {
            match e {
                Event::Command(c) if c == COMMAND => {
                    let open = !OPEN.get();
                    OPEN.set(open);
                    if open {
                        if let Err(e) = host::panel_open(SURFACE) {
                            host::log(&format!("the library did not open: {e:?}"));
                        }
                    } else {
                        host::panel_close(SURFACE);
                    }
                }
                Event::Ui(u) if u.surface == SURFACE => {
                    if u.action == "close" {
                        return OPEN.set(false);
                    }
                    LIB.with_borrow_mut(|l| {
                        let Some(l) = l else { return };
                        match (u.node.as_str(), u.action.as_str()) {
                            ("insert", "press") if !l.busy => insert(l),
                            (node, "change") => {
                                let v: serde_json::Value = serde_json::from_str(&u.value).unwrap_or_default();
                                l.pick(node, v.as_str().unwrap_or_default());
                            }
                            _ => {}
                        }
                    });
                    host::invalidate(SURFACE);
                }
                Event::Reply(r) if PENDING.get() == Some(r.request) => {
                    PENDING.set(None);
                    LIB.with_borrow_mut(|l| l.iter_mut().for_each(|l| l.busy = false));
                    if !r.ok && r.body == NO_DOCUMENT {
                        host::notify("insert.openDocumentFirst");
                    }
                    host::invalidate(SURFACE);
                }
                _ => {}
            }
        }

        fn deactivate() {}
    }

    export!(Screws);
}
