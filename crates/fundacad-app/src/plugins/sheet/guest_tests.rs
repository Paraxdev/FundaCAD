use std::path::{Path, PathBuf};

use crate::plugins::logic::{Broker, Event, Logic, Setup, UiEvent};
use crate::plugins::ui_tree;

fn package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Drawings")
}

/// Builds plugins/FundaCAD.Drawings/logic-rs for wasm32-wasip2.
fn drawings_logic() -> Vec<u8> {
    let dir = package().join("logic-rs");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("target"))
        .join("drawings-logic");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = std::process::Command::new(cargo)
        .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .expect("cargo runs");
    assert!(status.success(), "the drawings logic builds (needs rustup target add wasm32-wasip2)");
    std::fs::read(target.join("wasm32-wasip2").join("release").join("drawings_logic.wasm")).unwrap()
}

struct Blank;

impl Broker for Blank {
    fn doc_read(&mut self) -> Result<String, String> {
        Ok(r#"{"features":[]}"#.into())
    }
    fn param_get(&mut self, name: &str) -> Result<String, String> {
        Err(format!("no parameter {name}"))
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
    fn doc_data(&mut self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

#[test]
fn the_drawing_command_makes_a_sheet_the_app_can_draw() {
    let m =
        crate::plugins::Manifest::parse(&std::fs::read_to_string(package().join("manifest.json")).unwrap()).unwrap();
    let setup = Setup {
        id: m.id,
        grants: m.grants.into_iter().collect(),
        assets: Some(package().join("assets")),
        settings: None,
        broker: Box::new(Blank),
        generators: Default::default(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut l = Logic::load(&drawings_logic(), setup).unwrap();
    l.activate("en").unwrap();
    assert_eq!(l.take_outbox().commands, [("drawing".to_owned(), "command.drawing".to_owned())]);

    l.on_event(&Event::Command("drawing".into())).unwrap();
    assert!(l.take_outbox().data.is_none(), "nothing is kept before Create");
    ui_tree::parse(&l.render("panel").unwrap()).unwrap();

    let create =
        UiEvent { surface: "panel".into(), node: "create".into(), action: "press".into(), value: "null".into() };
    l.on_event(&Event::Ui(create)).unwrap();
    let out = l.take_outbox();
    assert!(out.data.is_some() && out.sheet.is_some() && !out.outlines.is_empty());
    ui_tree::parse(&l.render("panel").unwrap()).unwrap();
    ui_tree::parse(&l.render("sheet").unwrap()).unwrap();
}
