//! Technical drawings: sheets with views of the model, a title block and dimensions that follow it, kept in the
//! document and written as PDF, SVG and DXF.

#[cfg(target_arch = "wasm32")]
wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

pub mod compose;
pub mod desk;
pub mod dims;
pub mod dxf;
pub mod flat;
pub mod font;
pub mod layout;
pub mod model;
pub mod page;
pub mod paper;
pub mod pdf;
pub mod sides;
pub mod svg;
pub mod tree;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

pub const COMMAND: &str = "drawing";
pub const PANEL: &str = "panel";
pub const SHEET: &str = "sheet";
pub const FONT: &str = "fonts/jetbrains-mono-400.ttf";

/// The words the sheet itself carries, English where the language lacks one.
pub fn words(locale: &str) -> BTreeMap<String, String> {
    const EN: &str = include_str!("../../locales/en.json");
    let own = match locale {
        l if l.starts_with("de") => include_str!("../../locales/de.json"),
        l if l.starts_with("es") => include_str!("../../locales/es.json"),
        l if l.starts_with("fr") => include_str!("../../locales/fr.json"),
        l if l.starts_with("ja") => include_str!("../../locales/ja.json"),
        l if l.starts_with("zh") => include_str!("../../locales/zh-CN.json"),
        _ => EN,
    };
    let mut all: BTreeMap<String, String> = serde_json::from_str(EN).unwrap_or_default();
    all.extend(serde_json::from_str::<BTreeMap<String, String>>(own).unwrap_or_default());
    all
}

#[cfg(target_arch = "wasm32")]
mod guest {
    use std::cell::{Cell, RefCell};

    use super::desk::{Ask, Desk, Kind};
    use super::fundacad::app::host;
    use super::model::{Drawing, Standard};
    use super::*;

    thread_local! {
        static DESK: RefCell<Desk> = RefCell::default();
        static WORDS: RefCell<BTreeMap<String, String>> = RefCell::default();
        static LOCALE: RefCell<String> = RefCell::default();
        static FONT_BYTES: RefCell<Vec<u8>> = RefCell::default();
        static PANEL_OPEN: Cell<bool> = const { Cell::new(false) };
        static SHEET_OPEN: Cell<bool> = const { Cell::new(false) };
        /// What the document keeps for this plugin, and whether its own last edit is still to be told to it.
        static KEPT: RefCell<Option<String>> = const { RefCell::new(None) };
        static OWN: Cell<bool> = const { Cell::new(false) };
        static SAVES: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    const STANDARD: &str = "standard";

    fn word(key: &str) -> String {
        WORDS.with_borrow(|w| w.get(key).cloned().unwrap_or_else(|| key.to_owned()))
    }

    fn failed(key: &str, why: &str) {
        host::notify_with(key, &[("why".to_owned(), why.to_owned())], host::NoteTone::Error);
    }

    fn redraw() {
        host::invalidate(PANEL);
        host::invalidate(SHEET);
    }

    fn panel(on: bool) {
        PANEL_OPEN.set(on);
        if !on {
            return host::panel_close(PANEL);
        }
        if let Err(e) = host::panel_open(PANEL) {
            host::log(&format!("the panel did not open: {e:?}"));
        }
    }

    fn sheet(on: bool) {
        SHEET_OPEN.set(on);
        if !on {
            return host::sheet_close(SHEET);
        }
        if let Err(e) = host::sheet_open(SHEET) {
            host::log(&format!("the sheet did not open: {e:?}"));
        }
    }

    fn carry(d: &mut Desk, asks: Vec<Ask>) {
        for a in asks {
            match a {
                Ask::Outline(request) => match host::body_outline(&request) {
                    Ok(id) => d.asked(id),
                    Err(e) => d.trouble = Some(format!("{e:?}")),
                },
                Ask::Store(_) if KEPT.with_borrow(|k| *k == d.stored()) => {}
                Ask::Store(label) => match host::doc_data_set(d.stored().as_deref(), label) {
                    Ok(()) => {
                        KEPT.set(d.stored());
                        OWN.set(true);
                        if label == "step.create" {
                            let s = d.drawing().map_or(Standard::Iso, |d| d.standard);
                            let _ =
                                host::settings_set(STANDARD, if s == Standard::Ansi { "\"ansi\"" } else { "\"iso\"" });
                            sheet(true);
                        }
                    }
                    Err(e) => failed("error.store", &format!("{e:?}")),
                },
                Ask::Export(kind) => export(d, kind),
                Ask::Close => {
                    d.forget();
                    sheet(false);
                    panel(false);
                }
                Ask::Tell(key) => host::notify_with(key, &[], host::NoteTone::Info),
            }
        }
        redraw();
    }

    fn export(d: &Desk, kind: Kind) {
        if let Some(why) = d.unready() {
            return host::notify_with(why, &[], host::NoteTone::Info);
        }
        let made = FONT_BYTES.with_borrow(|f| LOCALE.with_borrow(|l| d.export(kind, f, l, &word)));
        match made {
            Ok((name, bytes)) => match host::file_save(&name, &bytes) {
                Ok(id) => SAVES.with_borrow_mut(|s| s.push(id)),
                Err(e) => failed("export.failed", &format!("{e:?}")),
            },
            Err(why) => failed("export.failed", &why),
        }
    }

    fn command(d: &mut Desk) {
        if SHEET_OPEN.get() {
            return if PANEL_OPEN.get() { carry(d, vec![Ask::Close]) } else { panel(true) };
        }
        if PANEL_OPEN.get() {
            d.new = None;
            return panel(false);
        }
        let data = match host::doc_data_get() {
            Ok(v) => v,
            Err(_) => return host::notify_with("error.noDocument", &[], host::NoteTone::Error),
        };
        match d.open(data.as_deref()) {
            Ok(true) => {
                sheet(true);
                panel(true);
                KEPT.set(d.stored());
                OWN.set(false);
                let asks = d.request().into_iter().collect();
                carry(d, asks);
            }
            Ok(false) => {
                let ansi = host::settings_get(STANDARD).as_deref() == Some("\"ansi\"");
                d.new = Some(Drawing::new(if ansi { Standard::Ansi } else { Standard::Iso }));
                panel(true);
                redraw();
            }
            Err(why) if why == "newer" => host::notify_with("error.newer", &[], host::NoteTone::Error),
            Err(why) => failed("error.read", &why),
        }
    }

    /// The model changed, or an undo changed the drawing itself.
    fn changed(d: &mut Desk) {
        if !SHEET_OPEN.get() {
            return;
        }
        let own = OWN.take();
        let data = host::doc_data_get().ok().flatten();
        match d.load(data.as_deref()) {
            Ok(true) if own && KEPT.with_borrow(|k| *k == d.stored()) => {}
            Ok(true) => {
                KEPT.set(d.stored());
                let asks = d.request().into_iter().collect();
                carry(d, asks);
            }
            _ => carry(d, vec![Ask::Close]),
        }
    }

    fn saved(ok: bool, body: &str) {
        match (ok, body) {
            (true, name) => {
                host::notify_with("export.saved", &[("name".to_owned(), name.to_owned())], host::NoteTone::Info)
            }
            (false, "cancelled") => {}
            (false, why) => failed("export.failed", why),
        }
    }

    struct Drawings;

    impl Guest for Drawings {
        fn activate(locale: String) -> Result<(), String> {
            WORDS.set(words(&locale));
            LOCALE.set(locale);
            FONT_BYTES.set(host::assets_read(FONT).map_err(|e| format!("{FONT}: {e:?}"))?);
            host::command_register(COMMAND, "command.drawing").map_err(|e| format!("{e:?}"))
        }

        fn render(surface: String) -> String {
            DESK.with_borrow(|d| match surface.as_str() {
                PANEL => tree::panel(d).to_string(),
                SHEET => tree::sheet(d, &word).map(|t| t.to_string()).unwrap_or_default(),
                _ => String::new(),
            })
        }

        fn on_event(e: Event) {
            DESK.with_borrow_mut(|d| match e {
                Event::Command(c) if c == COMMAND => command(d),
                Event::Ui(u) if u.surface == PANEL && u.action == "close" => {
                    PANEL_OPEN.set(false);
                    d.new = None;
                }
                Event::Ui(u) if u.surface == SHEET && u.action == "close" => {
                    SHEET_OPEN.set(false);
                    d.forget();
                    panel(false);
                }
                Event::Ui(u) if u.surface == PANEL => {
                    let v = serde_json::from_str(&u.value).unwrap_or_default();
                    let asks = d.panel(&u.node, &u.action, &v);
                    carry(d, asks);
                }
                Event::Ui(u) if u.surface == SHEET => {
                    let v = serde_json::from_str(&u.value).unwrap_or_default();
                    let (asks, again) = d.sheet(&u.action, &v);
                    if again || !asks.is_empty() {
                        carry(d, asks);
                    }
                }
                Event::Reply(r) if SAVES.with_borrow_mut(|s| s.extract_if(.., |i| *i == r.request).count() > 0) => {
                    saved(r.ok, &r.body)
                }
                Event::Reply(r) if d.answered(r.request, r.ok, &r.body) => redraw(),
                Event::DocumentChanged => changed(d),
                Event::LocaleChanged(l) => {
                    WORDS.set(words(&l));
                    LOCALE.set(l);
                    redraw();
                }
                _ => {}
            })
        }

        fn deactivate() {}
    }

    export!(Drawings);
}
