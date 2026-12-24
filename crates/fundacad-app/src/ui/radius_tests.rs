//! Corners nest and are squircles (docs/DESIGN.md 4.1 and 6.2). This reads the radius of every element: it comes
//! from a token or [`inner_radius`], never from a number, and a squircle follows it unless it is a pill.
//! Dots and handles painted into the 3D view with `corner_radii` are not elements and are not read.

use std::path::Path;

use super::tokens::*;

/// The file, the call and why it may stand.
const ALLOW: [(&str, &str, &str); 2] = [
    ("ui/look.rs", ".rounded(px(self.radius))", "applies a Look, whose own squircle flag follows below it"),
    ("shell/render_dock/shader_editor.rs", ".rounded(px(l.radius * z))", "applies a zoomed Look the same way"),
];

const SIDES: [&str; 10] = ["", "_t", "_r", "_b", "_l", "_tl", "_tr", "_bl", "_br", "_full"];

/// The text up to the bracket that closes the one `s` starts after.
fn inside(s: &str) -> &str {
    let mut depth = 1;
    for (i, c) in s.char_indices() {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if depth == 0 {
            return &s[..i];
        }
    }
    s
}

fn has_number(expr: &str) -> bool {
    expr.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .any(|w| w.starts_with(|c: char| c.is_ascii_digit()) || w.starts_with('.') && w.len() > 1)
}

/// An inset may be a number, the radius it is taken from may not.
fn is_literal(expr: &str) -> bool {
    match expr.split_once("inner_radius(") {
        Some((before, rest)) => {
            let args = inside(rest);
            has_number(before) || has_number(args.split(',').next().unwrap()) || has_number(&rest[args.len()..])
        }
        None => has_number(expr),
    }
}

fn faults(src: &str) -> Vec<String> {
    let src: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
    let mut out = vec![];
    for (at, _) in src.match_indices(".rounded") {
        let rest = &src[at + ".rounded".len()..];
        let Some((side, tail)) = rest.split_once('(') else { continue };
        if !side.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let arg = inside(tail);
        let call = format!(".rounded{side}({arg})");
        if !SIDES.contains(&side) {
            out.push(format!("{call} is a preset"));
            continue;
        }
        if side == "_full" || !arg.trim_start().starts_with("px(") && !arg.contains("rem") {
            continue;
        }
        let expr = arg.trim_start().trim_start_matches("px(");
        if is_literal(expr) {
            out.push(format!("{call} is a literal"));
        }
        let next = tail[arg.len() + 1..].trim_start();
        if !expr.contains("R_PILL") && !next.starts_with(".squircle()") && !next.starts_with(".rounded_") {
            out.push(format!("{call} has no squircle"));
        }
    }
    if src.contains("Look") {
        looks(&src, &mut out);
    }
    out
}

/// A kit look sets its corner as fields, the squircle anywhere in the same function.
fn looks(src: &str, out: &mut Vec<String>) {
    for (at, _) in src.match_indices(".radius = ") {
        let name = src[..at].rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap();
        // The view camera has a radius too.
        if name == "self" {
            continue;
        }
        let value = src[at + ".radius = ".len()..].split(';').next().unwrap();
        let start = src[..at].rfind("\n}").unwrap_or(0);
        let end = src[at..].find("\n}").map_or(src.len(), |e| at + e);
        let body = &src[start..end];
        if is_literal(value) {
            out.push(format!("{name}.radius = {value} is a literal"));
        }
        let squircle = body.contains(&format!("{name}.squircle = ")) || body.contains("card::look(");
        if value != "R_PILL" && !squircle {
            out.push(format!("{name}.radius = {value} has no squircle"));
        }
    }
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        if p.is_dir() {
            walk(&p, root, out);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            let found = faults(&std::fs::read_to_string(&p).unwrap());
            let kept =
                found.into_iter().filter(|f| !ALLOW.iter().any(|(file, call, _)| *file == name && f.starts_with(call)));
            out.extend(kept.map(|f| format!("{name}: {f}")));
        }
    }
}

#[test]
fn an_inner_corner_is_the_outer_less_the_inset() {
    assert_eq!([inner_radius(28., 4.), inner_radius(14., 14.), inner_radius(6., 9.)], [24., 0., 0.]);
    assert_eq!([OPT_ROW_RADIUS, MENU_ITEM_RADIUS], [19., 15.]);
}

#[test]
fn a_literal_or_a_plain_corner_is_a_fault() {
    let good = [
        "d.rounded(px(R_MD)).squircle()",
        "d.rounded(px(R_SM * z))\n    .squircle()",
        "d.rounded(px(inner_radius(R_MD, 1. + BORDER))).squircle()",
        "d.rounded_tl(px(R_LG))\n.rounded_tr(px(R_LG)).squircle()",
        "d.rounded(px(R_PILL)).rounded_full()",
        "// d.rounded(px(4.))",
        "ghosts.rounded(&entries)",
        "Look; self.radius = 3.;",
        "fn f() { let mut l = Look::new(t);\nl.squircle = true;\nl.radius = R_MD;\n}",
        "fn f() { let mut l = Look::new(t);\nl.radius = R_PILL;\n}",
        "lamp.radius = 4.;",
    ];
    for src in good {
        assert_eq!(faults(src), [""; 0], "{src}");
    }
    let bad = [
        ("d.rounded(px(4.)).squircle()", ".rounded(px(4.)) is a literal"),
        ("d.rounded(px(R_MD - 2.)).squircle()", ".rounded(px(R_MD - 2.)) is a literal"),
        ("d.rounded(px(inner_radius(9., 2.))).squircle()", ".rounded(px(inner_radius(9., 2.))) is a literal"),
        ("d.rounded(px(R_MD)).bg(c).squircle()", ".rounded(px(R_MD)) has no squircle"),
        ("d.rounded_md().squircle()", ".rounded_md() is a preset"),
        ("fn f() { let mut l = Look::new(t);\nl.squircle = true;\nl.radius = 4.;\n}", "l.radius = 4. is a literal"),
        (
            "fn a() { l.squircle = true;\n}\nfn f() { let mut l = Look::new(t);\nl.radius = R_MD;\n}",
            "l.radius = R_MD has no squircle",
        ),
    ];
    for (src, want) in bad {
        assert_eq!(faults(src), [want], "{src}");
    }
}

#[test]
fn every_corner_is_a_token_and_a_squircle() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = vec![];
    walk(&src, &src, &mut out);
    assert!(out.is_empty(), "use a radius token or inner_radius, then .squircle():\n{}", out.join("\n"));
}
