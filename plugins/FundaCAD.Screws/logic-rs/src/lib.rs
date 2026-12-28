//! The window side of Fasteners: the Library panel over the standards catalogue, which inserts the chosen fastener
//! through the engine's `fastener` generator as one undo step.

#[cfg(target_arch = "wasm32")]
wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

pub mod catalogue;
pub mod library;
pub mod search;
pub mod words;

pub const COMMAND: &str = "fasteners";
pub const STANDARD: &str = "standard-thread";
pub const SPECS_MENU: &str = "specs";
pub const GENERATOR: &str = "fastener";
/// Where a fastener stands without a picked face, at the origin along +Z, kept in the feature as the native did.
pub const HOME: &str = r#"{"origin":[0,0,0],"zAxis":[0,0,1]}"#;
pub const CATALOGUE: [&str; 3] = ["catalogue/metric.json", "catalogue/inch.json", "catalogue/threads.json"];
const NO_DOCUMENT: &str = "no document is open";
const CANCELLED: &str = "cancelled";

/// What the person is told when an insert's or a move's reply comes back: the key, its {name} values, and whether
/// it failed.
pub fn said(name: &str, ok: bool, body: &str, moved: bool) -> Option<(&'static str, Vec<(String, String)>, bool)> {
    let named = vec![("name".to_owned(), name.to_owned())];
    let (done, failed) =
        if moved { ("move.moved", "place.couldNotWhy") } else { ("insert.inserted", "insert.couldNotWhy") };
    match (ok, body) {
        (true, _) => Some((done, named, false)),
        (false, NO_DOCUMENT) => Some(("insert.openDocumentFirst", Vec::new(), true)),
        (false, CANCELLED) => None,
        (false, why) => Some((failed, [named, vec![("why".to_owned(), why.to_owned())]].concat(), true)),
    }
}

/// Where a drop landed, from its event value, None when it landed nowhere.
pub fn landed(value: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    v.get("placement").filter(|p| p.is_object()).map(|p| p.to_string())
}

/// The spec feature `id` was generated from, in the document JSON `doc`.
pub fn spec_of(doc: &str, id: &str) -> Option<serde_json::Value> {
    let doc: serde_json::Value = serde_json::from_str(doc).ok()?;
    let f = doc.get("features")?.as_array()?.iter().find(|f| f.get("id").and_then(|i| i.as_str()) == Some(id))?;
    f.get("generatedBy")?.get("spec").cloned()
}

#[cfg(target_arch = "wasm32")]
mod guest {
    use std::cell::{Cell, RefCell};

    use super::fundacad::app::host;
    use super::library::{Library, SIZES, SURFACE};
    use super::*;

    thread_local! {
        static LIB: RefCell<Option<Library>> = const { RefCell::new(None) };
        static OPEN: Cell<bool> = const { Cell::new(false) };
        /// The replies still out: request, fastener name, and whether it is a move.
        static PENDING: RefCell<Vec<(u64, String, bool)>> = const { RefCell::new(Vec::new()) };
    }

    fn read(name: &str) -> Result<Vec<u8>, String> {
        host::assets_read(name).map_err(|e| format!("{name}: {e:?}"))
    }

    /// Inserts the chosen fastener at `at`, or where the picked face says, at the origin without one.
    fn insert(l: &mut Library, at: Option<String>) {
        let spec = match l.spec() {
            Ok(s) => s,
            Err(e) => return host::notify_with(&e, &[], host::NoteTone::Error),
        };
        let at = at.or_else(|| host::selection_placement().ok().flatten()).unwrap_or_else(|| HOME.to_owned());
        let name = spec.get("name").and_then(serde_json::Value::as_str).unwrap_or("Fastener").to_owned();
        match host::shape_insert(GENERATOR, &spec.to_string(), Some(&at), &name) {
            Ok(id) => {
                PENDING.with_borrow_mut(|p| p.push((id, name, false)));
                l.busy = true;
            }
            Err(e) => {
                let args = [("name".to_owned(), name), ("why".to_owned(), format!("{e:?}"))];
                host::notify_with("insert.couldNotWhy", &args, host::NoteTone::Error)
            }
        }
    }

    /// Makes feature `id` again where it was dragged to.
    fn moved(value: &str) {
        let v: serde_json::Value = serde_json::from_str(value).unwrap_or_default();
        let id = v.get("feature").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        let Some(at) = landed(value) else {
            return host::notify_with("place.dropHint", &[], host::NoteTone::Info);
        };
        let Some(spec) = host::doc_read().ok().and_then(|d| spec_of(&d, &id)) else { return };
        let name = spec.get("name").and_then(serde_json::Value::as_str).unwrap_or("Fastener").to_owned();
        match host::shape_replace(&id, GENERATOR, &spec.to_string(), &at, "move.step") {
            Ok(request) => PENDING.with_borrow_mut(|p| p.push((request, name, true))),
            Err(e) => {
                let args = [("name".to_owned(), name), ("why".to_owned(), format!("{e:?}"))];
                host::notify_with("place.couldNotWhy", &args, host::NoteTone::Error)
            }
        }
    }

    struct Screws;

    impl Guest for Screws {
        fn activate(locale: String) -> Result<(), String> {
            let [m, i, t] = CATALOGUE;
            let cat = super::catalogue::Catalogue::read(&read(m)?, &read(i)?, &read(t)?)?;
            LIB.set(Some(Library::new(cat, &locale)));
            if let Err(e) = host::mover_register() {
                host::log(&format!("placed fasteners do not move: {e:?}"));
            }
            if let Err(e) = host::menu_register(SPECS_MENU, "context.fastenerSpecs") {
                host::log(&format!("no Fastener Specs row: {e:?}"));
            }
            host::command_register(COMMAND, "panel.title").map_err(|e| format!("{e:?}"))?;
            host::command_register(STANDARD, "tool.standardThread").map_err(|e| format!("{e:?}"))
        }

        fn render(surface: String) -> String {
            if surface != SURFACE {
                return String::new();
            }
            LIB.with_borrow(|l| l.as_ref().map(|l| l.tree().to_string()).unwrap_or_default())
        }

        fn on_event(e: Event) {
            match e {
                Event::Command(c) if c == STANDARD => {
                    if OPEN.replace(false) {
                        host::panel_close(SURFACE);
                    }
                    if let Err(e) = host::tool_start(STANDARD) {
                        host::log(&format!("Standard Thread could not start: {e:?}"));
                    }
                }
                Event::Command(c) if c == COMMAND => {
                    LIB.with_borrow_mut(|l| l.iter_mut().for_each(|l| l.document = None));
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
                Event::LocaleChanged(l) => {
                    LIB.with_borrow_mut(|lib| lib.iter_mut().for_each(|lib| lib.speak(&l)));
                    host::invalidate(SURFACE);
                }
                Event::Ui(u) if u.surface.is_empty() && u.action == "menu" && u.node == SPECS_MENU => {
                    let id: String = serde_json::from_str(&u.value).unwrap_or_default();
                    let Some(spec) = host::doc_read().ok().and_then(|d| spec_of(&d, &id)) else { return };
                    LIB.with_borrow_mut(|l| l.iter_mut().for_each(|l| l.document = Some(spec.clone())));
                    OPEN.set(true);
                    if let Err(e) = host::panel_open(SURFACE) {
                        host::log(&format!("the library did not open: {e:?}"));
                    }
                    host::invalidate(SURFACE);
                }
                Event::Ui(u) if u.surface.is_empty() && u.action == "move" => moved(&u.value),
                Event::Ui(u) if u.surface == SURFACE => {
                    if u.action == "close" {
                        return OPEN.set(false);
                    }
                    LIB.with_borrow_mut(|l| {
                        let Some(l) = l else { return };
                        let v: serde_json::Value = serde_json::from_str(&u.value).unwrap_or_default();
                        match (u.node.as_str(), u.action.as_str()) {
                            ("catalogue", "press") => l.document = None,
                            ("insert", "press") if !l.busy => insert(l, None),
                            (_, "drop") if !l.busy => {
                                if let Some(row) = v.get("item").and_then(serde_json::Value::as_str) {
                                    l.drop_row(row);
                                }
                                match landed(&u.value) {
                                    Some(at) => insert(l, Some(at)),
                                    None => host::notify_with("place.dropHint", &[], host::NoteTone::Info),
                                }
                            }
                            (node, "select") if node.starts_with(SIZES) => l.pick_row(v.as_str().unwrap_or_default()),
                            (node, "change") => l.pick(node, v.as_str().unwrap_or_default()),
                            _ => {}
                        }
                    });
                    host::invalidate(SURFACE);
                }
                Event::Reply(r) if PENDING.with_borrow(|p| p.iter().any(|(id, ..)| *id == r.request)) => {
                    let (_, name, is_move) = PENDING.with_borrow_mut(|p| {
                        let i = p.iter().position(|(id, ..)| *id == r.request).unwrap_or_default();
                        p.remove(i)
                    });
                    if !is_move {
                        LIB.with_borrow_mut(|l| l.iter_mut().for_each(|l| l.busy = false));
                    }
                    if let Some((key, args, error)) = said(&name, r.ok, &r.body, is_move) {
                        let tone = if error { host::NoteTone::Error } else { host::NoteTone::Info };
                        host::notify_with(key, &args, tone);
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
