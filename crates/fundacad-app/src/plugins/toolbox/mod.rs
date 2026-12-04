//! FundaCAD.PrintToolbox: print-friendly holes and edges. The engine builds its eight feature types in the plugin's
//! WebAssembly component; here are FundaCAD 1's tools (printForm.ts), their rows and their defaults. A face tool
//! starts on the faces already picked, a body tool on the bodies picked or, with none, the active body.

#[cfg(test)]
#[path = "toolbox_tests.rs"]
mod tests;

use std::cell::Cell;

use gpui::*;
use serde_json::{json, Map, Value};

use super::features::FeatureKind;
use super::Native;
use crate::commands::Group;
use crate::inspector::{ChoiceField, Kind, Rule, TargetField, TargetKind, ToggleField};
use crate::overlay::{self, Toast};
use crate::selection::{Pick, PickKind, Selection};
use crate::tools::{Start, Target, Tool};
use crate::viewport::Viewport;

pub const ID: &str = "FundaCAD.PrintToolbox";

pub const NATIVE: Native = Native {
    manifest: include_str!("../../../../../plugins/FundaCAD.PrintToolbox/manifest.json"),
    install,
    settings: None,
};

thread_local! {
    /// The Overhang card's build direction when a tool starts, FC1's draftConfig.dir, which `Tool::start` cannot see.
    static UP: Cell<&'static str> = const { Cell::new("+Z") };
}

pub fn set_build_dir(dir: &'static str) {
    UP.with(|d| d.set(dir));
}

/// What sets one tool apart, printForm.ts's PrintTool less its rows.
pub struct Spec {
    #[cfg_attr(not(test), allow(dead_code, reason = "the tests tie each spec to its tool"))]
    pub id: &'static str,
    pub ty: &'static str,
    pub bodies: bool,
    pub build_dir: bool,
    pub defaults: fn() -> Value,
}

pub const SPECS: [Spec; 8] = [
    Spec {
        id: "print-teardrop",
        ty: "teardropHole",
        bodies: false,
        build_dir: true,
        defaults: || json!({"angle": 45, "roof": "pointed", "flatHeight": 0}),
    },
    Spec {
        id: "print-roof-bridge",
        ty: "roofBridge",
        bodies: false,
        build_dir: true,
        defaults: || json!({"height": 0}),
    },
    Spec {
        id: "print-counterbore-bridge",
        ty: "counterboreBridge",
        bodies: false,
        build_dir: false,
        defaults: || json!({"layerHeight": 0.2, "layers": 2, "angle": 0}),
    },
    Spec {
        id: "print-sacrificial-layer",
        ty: "sacrificialLayer",
        bodies: false,
        build_dir: true,
        defaults: || json!({"layerHeight": 0.2, "layers": 1, "depth": 0, "side": "bottom"}),
    },
    Spec {
        id: "print-thread-ribs",
        ty: "threadRibs",
        bodies: false,
        build_dir: false,
        defaults: || json!({"ribCount": 3, "ribWidth": 0.6, "coreDiameter": 0, "startDepth": 0.5}),
    },
    Spec {
        id: "print-zip-tie-channel",
        ty: "zipTieChannel",
        bodies: false,
        build_dir: false,
        defaults: || json!({"channelWidth": 4, "channelHeight": 2, "insetDepth": 2, "span": 10, "angle": 0}),
    },
    Spec {
        id: "print-elephant-foot-chamfer",
        ty: "elephantFootChamfer",
        bodies: true,
        build_dir: true,
        defaults: || json!({"size": 0.4}),
    },
    Spec {
        id: "print-vertical-fillet",
        ty: "verticalFillet",
        bodies: true,
        build_dir: true,
        defaults: || json!({"radius": 2}),
    },
];

pub static TOOLS: [Tool; 8] = [
    Tool { id: "print-teardrop", label: "toolbox.tool.teardrop", start: |_, s| start(&SPECS[0], s) },
    Tool { id: "print-roof-bridge", label: "toolbox.tool.roofBridge", start: |_, s| start(&SPECS[1], s) },
    Tool { id: "print-counterbore-bridge", label: "toolbox.tool.counterboreBridge", start: |_, s| start(&SPECS[2], s) },
    Tool { id: "print-sacrificial-layer", label: "toolbox.tool.sacrificialLayer", start: |_, s| start(&SPECS[3], s) },
    Tool { id: "print-thread-ribs", label: "toolbox.tool.threadRibs", start: |_, s| start(&SPECS[4], s) },
    Tool { id: "print-zip-tie-channel", label: "toolbox.tool.zipTieChannel", start: |_, s| start(&SPECS[5], s) },
    Tool {
        id: "print-elephant-foot-chamfer",
        label: "toolbox.tool.elephantFootChamfer",
        start: |_, s| start(&SPECS[6], s),
    },
    Tool { id: "print-vertical-fillet", label: "toolbox.tool.verticalFillet", start: |_, s| start(&SPECS[7], s) },
];

fn install(viewport: &Entity<Viewport>, _window: &mut Window, cx: &mut App) -> AnyView {
    for tool in &TOOLS {
        let v = viewport.clone();
        super::command(cx, ID, tool.id, tool.label, Group::Tools, move |_, cx| {
            if v.read(cx).doc().is_some() && v.read(cx).body_count() == 0 {
                let why = crate::i18n::tr!("toolbox.status.createBody", tool = crate::i18n::t(tool.label));
                return overlay::toast(cx, Toast::info(why));
            }
            let up = v.read(cx).inspecting().shade.up;
            set_build_dir(crate::inspect::overhang::DIRECTIONS[up.min(5)]);
            crate::shell::start_tool_at_once(&v, tool, cx);
        });
    }
    cx.new(|_| Empty).into()
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// FaceTool.start and BodyTool.run with featureFor's defaults: the faces picked, else wait for them; the bodies
/// picked, a face standing for its body, else none, which the engine reads as the active body.
pub fn start(spec: &Spec, sel: &Selection) -> Result<Start, String> {
    let mut feature = json!({"type": spec.ty});
    if let (Some(f), Some(d)) = (feature.as_object_mut(), (spec.defaults)().as_object()) {
        f.extend(d.clone());
    }
    if spec.build_dir {
        feature["buildDir"] = json!(UP.with(Cell::get));
    }
    if spec.bodies {
        let bodies = crate::tools::bodies(sel);
        if !bodies.is_empty() {
            feature["bodies"] = json!(bodies);
        }
        return Ok(Start { feature, need: Vec::new() });
    }
    let faces: Vec<Value> = sel.of(PickKind::Face).into_iter().filter_map(Pick::selector).collect();
    if !faces.is_empty() {
        feature["faces"] = json!(faces);
    }
    Ok(Start { feature, need: vec![Target { field: "faces", kind: PickKind::Face, many: true }] })
}

const BUILD_DIRS: &[(&str, &str)] =
    &[("+Z", "+Z"), ("-Z", "-Z"), ("+X", "+X"), ("-X", "-X"), ("+Y", "+Y"), ("-Y", "-Y")];

const BUILD_DIR: ChoiceField =
    ChoiceField { field: "buildDir", label: "toolbox.field.buildDir", options: BUILD_DIRS, fallback: "+Z" };

const ROOF: ChoiceField = ChoiceField {
    field: "roof",
    label: "toolbox.field.roof",
    options: &[("pointed", "toolbox.field.roof.pointed"), ("flat", "toolbox.field.roof.flat")],
    fallback: "pointed",
};

const SIDE: ChoiceField = ChoiceField {
    field: "side",
    label: "toolbox.field.closeEnd",
    options: &[("bottom", "toolbox.field.closeEnd.bottom"), ("top", "toolbox.field.closeEnd.top")],
    fallback: "bottom",
};

const FACES: &[TargetField] = &[TargetField {
    field: "faces",
    label: "selectionTarget.faces",
    kind: TargetKind::Face,
    region: false,
    when_empty: None,
    also_reads: None,
}];

const BODIES: &[TargetField] = &[TargetField {
    field: "bodies",
    label: "selectionTarget.bodies",
    kind: TargetKind::Body,
    region: false,
    when_empty: Some("selectionTarget.empty.activeBody"),
    also_reads: None,
}];

use Kind::{Angle as A, Count as C, Length as L};

const fn kind(
    ty: &'static str,
    glyph: &'static str,
    name: &'static str,
    nums: &'static [(&'static str, &'static str, Kind)],
    choices: &'static [ChoiceField],
    toggles: &'static [ToggleField],
    targets: &'static [TargetField],
    rule: fn(&str) -> Rule,
    absent: fn(&str) -> Option<f64>,
    short: fn(&Map<String, Value>) -> Option<&'static str>,
) -> FeatureKind {
    FeatureKind {
        ty,
        glyph,
        name,
        nums,
        more: |_| Vec::new(),
        choices,
        toggles,
        files: &[],
        targets,
        applies,
        label: |_, _| None,
        placed: |_, _, _| Ok(()),
        absent,
        rule,
        short,
        form: None,
    }
}

pub const KINDS: [FeatureKind; 8] = [
    kind(
        "teardropHole",
        "toolbox/teardrop",
        "toolbox.tool.teardrop",
        &[("angle", "toolbox.field.roofAngle", A), ("flatHeight", "toolbox.field.flatHeight", L)],
        &[BUILD_DIR, ROOF],
        &[],
        FACES,
        |f| match f {
            "angle" => between(10., 80.),
            _ => rule(f),
        },
        |f| match f {
            "angle" => Some(45.),
            _ => absent(f),
        },
        |f| faces_short(f, "toolbox.pick.teardrop"),
    ),
    kind(
        "roofBridge",
        "toolbox/roofBridge",
        "toolbox.tool.roofBridge",
        &[("height", "toolbox.field.extraHeight", L)],
        &[BUILD_DIR],
        &[],
        FACES,
        rule,
        absent,
        |f| faces_short(f, "toolbox.pick.roofBridge"),
    ),
    kind(
        "counterboreBridge",
        "toolbox/counterboreBridge",
        "toolbox.tool.counterboreBridge",
        &[
            ("layerHeight", "toolbox.field.layerHeight", L),
            ("layers", "toolbox.field.layers", C),
            ("angle", "toolbox.field.slotAngle", A),
        ],
        &[],
        &[],
        FACES,
        |f| match f {
            "layers" => Rule { integer: true, ..between(1., 3.) },
            _ => rule(f),
        },
        |f| match f {
            "layers" => Some(2.),
            _ => absent(f),
        },
        |f| faces_short(f, "toolbox.pick.counterbore"),
    ),
    kind(
        "sacrificialLayer",
        "toolbox/sacrificialLayer",
        "toolbox.tool.sacrificialLayer",
        &[
            ("layerHeight", "toolbox.field.layerHeight", L),
            ("layers", "toolbox.field.layers", C),
            ("depth", "toolbox.field.depth", L),
        ],
        &[BUILD_DIR, SIDE],
        &[],
        FACES,
        |f| match f {
            "layers" => Rule { integer: true, ..between(1., 5.) },
            _ => rule(f),
        },
        |f| match f {
            "layers" => Some(1.),
            _ => absent(f),
        },
        |f| faces_short(f, "toolbox.pick.sacrificial"),
    ),
    kind(
        "threadRibs",
        "toolbox/threadRibs",
        "toolbox.tool.threadRibs",
        &[
            ("ribCount", "toolbox.field.ribCount", C),
            ("ribWidth", "toolbox.field.ribWidth", L),
            ("coreDiameter", "toolbox.field.coreDiameter", L),
            ("startDepth", "toolbox.field.startDepth", L),
        ],
        &[],
        &[],
        FACES,
        rule,
        absent,
        |f| faces_short(f, "toolbox.pick.threadRibs"),
    ),
    kind(
        "zipTieChannel",
        "toolbox/zipTieChannel",
        "toolbox.tool.zipTieChannel",
        &[
            ("channelWidth", "toolbox.field.channelWidth", L),
            ("channelHeight", "toolbox.field.channelHeight", L),
            ("insetDepth", "toolbox.field.insetDepth", L),
            ("span", "toolbox.field.span", L),
            ("angle", "toolbox.field.angle", A),
        ],
        &[],
        &[ToggleField { field: "allowBreakthrough", label: "toolbox.field.allowBreakthrough", fallback: false }],
        FACES,
        rule,
        absent,
        |f| faces_short(f, "toolbox.pick.zipTie"),
    ),
    kind(
        "elephantFootChamfer",
        "toolbox/elephantFootChamfer",
        "toolbox.tool.elephantFootChamfer",
        &[("size", "toolbox.field.chamferSize", L)],
        &[BUILD_DIR],
        &[],
        BODIES,
        rule,
        absent,
        |_| None,
    ),
    kind(
        "verticalFillet",
        "toolbox/verticalFillet",
        "toolbox.tool.verticalFillet",
        &[("radius", "toolbox.field.radius", L)],
        &[BUILD_DIR],
        &[ToggleField { field: "onlyConvex", label: "toolbox.field.onlyConvex", fallback: false }],
        BODIES,
        rule,
        absent,
        |_| None,
    ),
];

const fn between(lo: f64, hi: f64) -> Rule {
    Rule { positive: false, at_least: Some(lo), at_most: Some(hi), integer: false }
}

/// teardropFieldApplies: the flat height means something only under a flat roof.
pub fn applies(field: &str, v: &Map<String, Value>) -> bool {
    field != "flatHeight" || v.get("roof").and_then(Value::as_str) == Some("flat")
}

/// The ranges the engine's builders refuse past (geometry-rs holes.rs, layers.rs, ribs.rs, zip.rs, edges.rs).
pub fn rule(field: &str) -> Rule {
    match field {
        "layerHeight" => between(0.01, 5.),
        "ribCount" => Rule { integer: true, ..between(3., 8.) },
        "ribWidth" | "channelWidth" | "channelHeight" | "insetDepth" | "span" => {
            Rule { positive: true, ..Rule::default() }
        }
        "flatHeight" | "height" | "depth" | "coreDiameter" | "startDepth" => {
            Rule { at_least: Some(0.), ..Rule::default() }
        }
        "size" => between(0.01, 20.),
        "radius" => between(0.01, 100.),
        _ => Rule::default(),
    }
}

/// The values the engine reads for a field left out.
pub fn absent(field: &str) -> Option<f64> {
    Some(match field {
        "angle" | "flatHeight" | "height" | "depth" | "coreDiameter" => 0.,
        "layerHeight" => 0.2,
        "ribCount" => 3.,
        "ribWidth" => 0.6,
        "startDepth" => 0.5,
        "channelWidth" => 4.,
        "channelHeight" | "insetDepth" | "radius" => 2.,
        "span" => 10.,
        "size" => 0.4,
        _ => return None,
    })
}

fn faces_short(f: &Map<String, Value>, hint: &'static str) -> Option<&'static str> {
    let none = f.get("faces").is_none_or(|v| v.is_null() || v.as_array().is_some_and(Vec::is_empty));
    none.then_some(hint)
}
