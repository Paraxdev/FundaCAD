use std::path::Path;

use gpui::{div, Div, Styled};

use super::{wash, Wash};
use crate::theme::Rgb;

fn paint(d: &mut Div) -> (Option<Rgb>, Option<Rgb>, Option<Rgb>) {
    let s = d.style();
    let bg = s.background.as_ref().and_then(|f| f.color()).and_then(|b| b.as_solid()).map(Rgb::from);
    (bg, s.text.color.map(Rgb::from), s.border_color.map(Rgb::from))
}

fn near(a: Option<Rgb>, b: Option<Rgb>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a].iter().all(|d| d.abs() < 1e-4),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn rgb(r: f32, g: f32, b: f32, a: f32) -> Rgb {
    Rgb { r, g, b, a }
}

const BG: Rgb = Rgb { r: 0.12, g: 0.31, b: 0.47, a: 0.9 };
const FG: Rgb = Rgb { r: 0.66, g: 0.58, b: 0.21, a: 1. };
const EDGE: Rgb = Rgb { r: 0.27, g: 0.73, b: 0.39, a: 0.6 };

fn dressed() -> Div {
    div().bg(BG).text_color(FG).border_color(EDGE)
}

#[test]
fn a_wash_leaves_the_rest_colours_alone_and_lands_on_its_own() {
    let to = Wash::bg(rgb(0.81, 0.17, 0.25, 0.35)).fg(rgb(0.93, 0.9, 0.86, 1.)).edge(rgb(0.4, 0.55, 0.95, 1.));
    let mut rest = dressed();
    wash(&mut rest, to, 0.);
    let want = (Some(BG), Some(FG), Some(EDGE));
    let got = paint(&mut rest);
    assert!(near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2), "{got:?}");
    let mut full = dressed();
    wash(&mut full, to, 1.);
    let got = paint(&mut full);
    assert!(near(got.0, to.bg) && near(got.1, to.fg) && near(got.2, to.edge), "{got:?}");
}

#[test]
fn a_wash_midway_sits_between_rest_and_hover() {
    let to = Wash::bg(rgb(0.81, 0.17, 0.25, 0.9)).fg(rgb(0.93, 0.9, 0.86, 1.)).edge(rgb(0.4, 0.55, 0.95, 0.6));
    let mut d = dressed();
    wash(&mut d, to, 0.3);
    let got = paint(&mut d);
    let want =
        (Some(to.bg.unwrap().mix(0.3, BG)), Some(to.fg.unwrap().mix(0.3, FG)), Some(to.edge.unwrap().mix(0.3, EDGE)));
    assert!(near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2), "{got:?} vs {want:?}");
}

#[test]
fn a_wash_touches_only_the_colours_it_names() {
    let mut d = div().bg(BG);
    wash(&mut d, Wash::bg(rgb(0.3, 0.2, 0.7, 0.5)), 1.);
    let got = paint(&mut d);
    assert!(near(got.0, Some(rgb(0.3, 0.2, 0.7, 0.5))) && got.1.is_none() && got.2.is_none(), "{got:?}");
}

#[test]
fn an_unset_background_and_border_rest_transparent_and_an_inherited_text_switches_halfway() {
    let to = Wash::bg(rgb(0.3, 0.2, 0.7, 0.8)).fg(FG).edge(EDGE);
    let mut before = div();
    wash(&mut before, to, 0.49);
    let got = paint(&mut before);
    let want = (Some(to.bg.unwrap().fade(0.49)), None, Some(EDGE.fade(0.49)));
    assert!(near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2), "{got:?} vs {want:?}");
    let mut at = div();
    wash(&mut at, to, 0.5);
    assert!(near(paint(&mut at).1, Some(FG)));
}

fn native_hovers(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path != root.join("viewport") {
                native_hovers(&path, root, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for (n, line) in text.lines().enumerate() {
                if line.contains(concat!(".hover", "(|")) || line.contains(concat!(".hover", "(move |")) {
                    let file = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                    out.push(format!("{file}:{}", n + 1));
                }
            }
        }
    }
}

#[test]
fn chrome_hovers_ease_instead_of_switching_at_once() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    native_hovers(&root, &root, &mut found);
    assert_eq!(found, Vec::<String>::new());
}
