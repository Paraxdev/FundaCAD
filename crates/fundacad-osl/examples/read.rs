//! Reads .osl files and prints how many steps each takes, or the line that cannot be drawn.

use fundacad_osl::{Given, Script};

fn main() {
    for path in std::env::args().skip(1) {
        let source = match std::fs::read(&path) {
            Ok(s) => String::from_utf8_lossy(&s).into_owned(),
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        match Script::read(&source) {
            Err(e) => println!("{path}: {e}"),
            Ok(s) => {
                let steps = |g: Given| s.flat(&|_| g).map(|f| f.steps.len()).map_err(|e| e.to_string());
                let (own, wired) = (steps(Given::Default), steps(Given::Wired));
                println!("{path}: ok, {} in, {} out, {own:?} steps, {wired:?} wired", s.inputs.len(), s.outputs.len());
            }
        }
    }
}
