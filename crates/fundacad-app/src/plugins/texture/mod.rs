//! FundaCAD.Texture: a printed relief on picked faces or a whole body. The engine's `texture` feature, the plugin's
//! WebAssembly component, displaces the surface; here is FundaCAD 1's tool and its rows. A body picked before the tool
//! starts is textured whole, as FC1's Whole Body mode, picked faces texture only themselves.

#[cfg(test)]
#[path = "texture_tests.rs"]
mod tests;

use gpui::*;
use serde_json::{json, Map, Value};

use super::features::{FeatureKind, FileField};
use super::Native;
use crate::commands::Group;
use crate::inspector::{ChoiceField, Kind, Opt, Rule, TargetField, TargetKind, ToggleField};
use crate::overlay::{self, Toast};
use crate::selection::{Pick, PickKind, Selection};
use crate::tools::{Doc, Start, Target, Tool};
use crate::viewport::Viewport;

pub const ID: &str = "FundaCAD.Texture";
pub const TYPE: &str = "texture";

pub const NATIVE: Native =
    Native { manifest: include_str!("../../../../../plugins/FundaCAD.Texture/manifest.json"), install, settings: None };

pub static TOOL: Tool = Tool { id: "texture", label: "texture.tool.texture", start };

fn install(viewport: &Entity<Viewport>, _window: &mut Window, cx: &mut App) -> AnyView {
    let v = viewport.clone();
    super::command(cx, ID, TOOL.id, TOOL.label, Group::Tools, move |_, cx| {
        if v.read(cx).doc().is_some() && v.read(cx).body_count() == 0 {
            return overlay::toast(cx, Toast::info(crate::i18n::t("texture.status.needBody")));
        }
        crate::shell::start_tool(&v, &TOOL, cx);
    });
    cx.new(|_| Empty).into()
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

const ANGLE_KINDS: &[&str] =
    &["knurl", "hex", "waves", "ribs", "stripes", "grid", "dots", "brick", "basket", "carbon", "isogrid", "grip"];
const SEED_KINDS: &[&str] = &["voronoi", "noise", "leather"];

/// TEXTURE_KIND_GROUPS flattened, in FC1's order: geometric, organic, functional, image.
const KINDS: &[Opt] = &[
    ("knurl", "texture.kind.knurl"),
    ("hex", "texture.kind.hex"),
    ("waves", "texture.kind.waves"),
    ("ribs", "texture.kind.ribs"),
    ("stripes", "texture.kind.stripes"),
    ("grid", "texture.kind.grid"),
    ("dots", "texture.kind.dots"),
    ("brick", "texture.kind.brick"),
    ("isogrid", "texture.kind.isogrid"),
    ("basket", "texture.kind.basket"),
    ("carbon", "texture.kind.carbon"),
    ("voronoi", "texture.kind.voronoi"),
    ("noise", "texture.kind.noise"),
    ("leather", "texture.kind.leather"),
    ("grip", "texture.kind.grip"),
    ("image", "texture.kind.image"),
];

const fn choice(
    field: &'static str,
    label: &'static str,
    options: &'static [Opt],
    fallback: &'static str,
) -> ChoiceField {
    ChoiceField { field, label, options, fallback }
}

const CHOICES: &[ChoiceField] = &[
    choice("kind", "texture.field.pattern", KINDS, "knurl"),
    choice(
        "profile",
        "texture.field.surface",
        &[("facet", "texture.option.faceted"), ("round", "texture.option.smooth")],
        "facet",
    ),
    choice(
        "direction",
        "texture.field.direction",
        &[("out", "texture.option.emboss"), ("in", "texture.option.deboss"), ("both", "texture.option.symmetric")],
        "out",
    ),
    choice(
        "projection",
        "texture.field.projection",
        &[("triplanar", "texture.option.triplanar"), ("box", "texture.option.box"), ("auto", "texture.option.planar")],
        "triplanar",
    ),
];

const TOGGLES: &[ToggleField] = &[ToggleField { field: "invert", label: "texture.field.invert", fallback: false }];

const FILES: &[FileField] = &[FileField {
    field: "imagePath",
    label: "texture.field.heightmap",
    filter: ("texture.file.images", &["png", "jpg", "jpeg", "bmp"]),
}];

use Kind::{Angle as A, Count as C, Length as L};

const NUMS: &[(&str, &str, Kind)] = &[
    ("depth", "texture.field.depth", L),
    ("scale", "texture.field.scale", L),
    ("angle", "texture.field.angle", A),
    ("offset", "texture.field.offset", L),
    ("sharpness", "texture.field.sharpness", C),
    ("boundaryInset", "texture.field.edgeBlend", L),
    ("grime", "texture.field.grime", C),
    ("smooth", "texture.field.soften", C),
    ("seamBlend", "texture.field.seamBlend", C),
    ("seamBand", "texture.field.seamBand", C),
    ("amplitude", "texture.field.amplitude", C),
    ("slopeMin", "texture.field.slopeMin", A),
    ("slopeMax", "texture.field.slopeMax", A),
    ("targetEdge", "texture.field.meshDetail", L),
    ("triBudget", "texture.field.maxTriangles", C),
    ("seed", "texture.field.seed", C),
];

const TARGETS: &[TargetField] = &[
    TargetField {
        field: "faces",
        label: "texture.field.faces",
        kind: TargetKind::Face,
        region: false,
        when_empty: Some("texture.field.facesEmpty"),
        also_reads: None,
    },
    TargetField {
        field: "body",
        label: "texture.field.body",
        kind: TargetKind::Body,
        region: false,
        when_empty: Some("selectionTarget.empty.activeBody"),
        also_reads: None,
    },
];

pub const KIND: FeatureKind = FeatureKind {
    ty: TYPE,
    glyph: "texture/texture",
    name: "texture.tool.texture",
    nums: NUMS,
    more: |_| Vec::new(),
    choices: CHOICES,
    toggles: TOGGLES,
    files: FILES,
    targets: TARGETS,
    applies,
    label,
    placed,
    absent,
    rule,
    short,
    form: None,
};

fn text<'a>(v: &'a Map<String, Value>, key: &str, default: &'a str) -> &'a str {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(default)
}

/// textureFieldApplies: a voronoi has a Seed, a knurl an Angle, only a heightmap reads its image.
pub fn applies(field: &str, v: &Map<String, Value>) -> bool {
    let kind = text(v, "kind", "knurl");
    let projects = kind != "image";
    let angled = ANGLE_KINDS.contains(&kind);
    match field {
        "angle" => angled,
        "seed" => SEED_KINDS.contains(&kind),
        "invert" | "imagePath" => kind == "image",
        "projection" => projects,
        "seamBlend" => projects && text(v, "projection", "triplanar") == "triplanar",
        "seamBand" => projects && text(v, "projection", "triplanar") == "box",
        "sharpness" => angled && !(text(v, "profile", "facet") == "facet" && kind == "waves"),
        _ => true,
    }
}

/// sharpnessLabel: on a smooth profile it is how crisp the crests are, on a faceted one the flat land on them.
fn label(field: &str, v: &Map<String, Value>) -> Option<&'static str> {
    (field == "sharpness").then(|| match text(v, "profile", "facet") {
        "round" => "texture.sharp.round",
        _ => "texture.sharp.facet",
    })
}

fn blank(f: &Map<String, Value>, key: &str) -> bool {
    f.get(key).is_none_or(|v| v.is_null() || v == "" || v.as_array().is_some_and(Vec::is_empty))
}

/// A picked face carries its body, the one the texture is built on, so faces of a second body are refused, as
/// FC1's buildFeature dropped them. Another body picked whole lets go of the faces on the first.
fn placed(f: &mut Map<String, Value>, field: &str, value: &Value) -> Result<(), &'static str> {
    match field {
        "faces" => {
            let Some(body) = value.get("body") else { return Ok(()) };
            if !blank(f, "faces") && f.get("body").is_some_and(|b| b != body) {
                return Err("texture.status.oneBody");
            }
            f.insert("body".into(), body.clone());
        }
        "body" if f.get("body") != Some(value) => {
            f.remove("faces");
        }
        _ => {}
    }
    Ok(())
}

/// toTextureValues' clamps, which the engine refuses past.
fn rule(field: &str) -> Rule {
    match field {
        "depth" | "scale" => Rule { positive: true, ..Rule::default() },
        "triBudget" => Rule { integer: true, at_least: Some(0.), ..Rule::default() },
        "seed" => Rule { integer: true, ..Rule::default() },
        "grime" | "smooth" | "seamBlend" | "seamBand" | "amplitude" | "slopeMin" | "slopeMax" | "targetEdge"
        | "boundaryInset" => Rule { at_least: Some(0.), ..Rule::default() },
        _ => Rule::default(),
    }
}

fn short(f: &Map<String, Value>) -> Option<&'static str> {
    (blank(f, "faces") && blank(f, "body")).then_some("texture.status.pickTarget")
}

/// The defaults the engine reads for a field left out (spec.rs).
fn absent(field: &str) -> Option<f64> {
    Some(match field {
        "angle" | "offset" | "boundaryInset" | "grime" | "smooth" | "slopeMin" | "targetEdge" | "triBudget" => 0.,
        "sharpness" | "seamBlend" | "seamBand" => 0.5,
        "amplitude" => 1.,
        "depth" => 0.4,
        "scale" => 2.,
        "slopeMax" => 180.,
        _ => return None,
    })
}

/// TextureTool.start with FC1's defaults: the faces picked on the first body they reach, else the first body picked.
pub fn start(_: &Doc, sel: &Selection) -> Result<Start, String> {
    let body = crate::tools::bodies(sel).into_iter().next();
    let faces: Vec<Value> =
        sel.of(PickKind::Face).into_iter().filter(|p| p.body() == body.as_deref()).filter_map(Pick::selector).collect();
    let mut feature = json!({
        "type": TYPE,
        "kind": "knurl",
        "depth": 0.4,
        "scale": 2,
        "profile": "facet",
        "direction": "out",
        "sharpness": 0.5,
        "seed": 1,
    });
    if let Some(b) = &body {
        feature["body"] = json!(b);
    }
    let whole = body.is_some() && faces.is_empty();
    if !faces.is_empty() {
        feature["faces"] = json!(faces);
    }
    let need = match whole {
        true => Vec::new(),
        false => vec![Target { field: "faces", kind: PickKind::Face, many: true }],
    };
    Ok(Start { feature, need })
}
