//! How a part is made and what it is made of: the way it gives, where, and how far off that is.

use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

use super::stress_ops::{bar, cantilever, error_of, face, num, run, warnings_of, with};

/// The bar pulled along its length with 1000 N, 10 MPa over its section.
fn pulled(extra: Value) -> Value {
    let base = json!({
        "document": bar(), "body": "body1",
        "fixed": [face([-1.0, 0.0, 0.0])],
        "loads": [{"faces": [face([1.0, 0.0, 0.0])], "force": [1000, 0, 0]}],
        "size": 3, "refine": "off",
    });
    let r = run(with(base, extra));
    assert!(r.get("error").is_none(), "{r}");
    r
}

/// With no Poisson's ratio the clamp does not pinch the bar.
fn plain_plastic() -> Value {
    json!({"E": 2000, "nu": 0, "yield": 50, "elongation": 100})
}

#[test]
fn a_printed_bar_holds_half_as_much_pulled_across_its_layers() {
    let along = pulled(json!({"material": plain_plastic(), "made": "printed", "layers": [0, 0, 1]}));
    let across = pulled(json!({"material": plain_plastic(), "made": "printed", "layers": [2, 0, 0]}));
    assert_eq!((&along["failure"]["mode"], &across["failure"]["mode"]), (&json!("yield"), &json!("split")));
    let ratio = num(&along["safetyFactor"]) / num(&across["safetyFactor"]);
    // Both peak at the clamp's corner, where the shear beside the pull counts a few percent more between layers.
    assert!((ratio - 2.0).abs() < 0.08, "{ratio}");
    assert_eq!(num(&across["failure"]["strength"]), 25.0);
    let stretch = num(&across["maxDisplacement"]["value"]) / num(&along["maxDisplacement"]["value"]);
    assert!((stretch - 1.0 / 0.9).abs() < 0.01, "{stretch}");
    assert!(!warnings_of(&across).contains("printed parts are weaker"), "{across}");

    // Pressing the layers together does not part them.
    let pressed = run(with(
        json!({
            "document": bar(), "body": "body1", "fixed": [face([-1.0, 0.0, 0.0])], "size": 3, "refine": "off",
            "loads": [{"faces": [face([1.0, 0.0, 0.0])], "force": [-1000, 0, 0]}],
        }),
        json!({"material": plain_plastic(), "layers": [1, 0, 0]}),
    ));
    assert_eq!(pressed["failure"]["mode"], "yield", "{pressed}");
}

#[test]
fn layer_lines_off_is_the_plain_answer() {
    let plain = run(cantilever(json!("PETG"), 3.0));
    let mut off = run(with(cantilever(json!("PETG"), 3.0), json!({"made": "printed"})));
    assert_eq!(off.as_object_mut().unwrap().remove("made"), Some(json!("printed")));
    assert_eq!(off, plain);
    assert!(warnings_of(&plain).contains("printed parts are weaker"));

    let on = run(with(cantilever(json!("PETG"), 3.0), json!({"made": "printed", "layers": [1, 0, 0]})));
    assert_eq!(on["failure"]["mode"], "split", "{on}");
    assert!(num(&on["safetyFactor"]) < 0.5 * num(&plain["safetyFactor"]));
}

#[test]
fn a_steel_cantilever_bends_as_worked_out_by_hand() {
    let r = run(with(cantilever(json!("steel"), 2.5), json!({"made": "metal"})));
    let (p, l, e): (f64, f64, f64) = (100.0, 100.0, 210_000.0);
    let i = 10.0 * 10.0f64.powi(3) / 12.0;
    let want = p * l.powi(3) / (3.0 * e * i) + p * l / (5.0 / 6.0 * e / 2.6 * 100.0);
    let got = num(&r["maxDisplacement"]["value"]);
    assert!((got - want).abs() < 0.03 * want, "{got} vs {want}");
    assert_eq!(r["failure"]["mode"], "yield");
    assert_eq!(r["failure"]["at"], r["maxVonMises"]["at"]);
    let sf = num(&r["safetyFactor"]);
    assert!((sf - 235.0 / num(&r["maxVonMises"]["value"])).abs() < 1e-4 * sf);
}

#[test]
fn a_brittle_material_snaps_and_a_rubbery_one_is_not_judged() {
    let resin = run(cantilever(json!("standard resin"), 3.0));
    assert_eq!(resin["made"], "resin");
    assert_eq!((&resin["failure"]["mode"], num(&resin["failure"]["needs"])), (&json!("snap"), 2.0));
    let stress = num(&resin["failure"]["stress"]);
    assert!(stress >= num(&resin["maxVonMises"]["value"]), "{resin}");
    assert!((num(&resin["safetyFactor"]) - 65.0 / stress).abs() < 1e-4);
    assert!(num(&resin["failure"]["at"][0]) < 5.0, "{resin}");

    let rubber = run(cantilever(json!("TPU"), 3.0));
    assert_eq!((&rubber["failure"], &rubber["safetyFactor"]), (&Value::Null, &Value::Null));
    assert!(num(&rubber["maxDisplacement"]["value"]) > 1.0);

    // A study from before materials knew how a part is made keeps its answer.
    let old = run(cantilever(json!("PLA"), 3.0));
    assert_eq!(old["failure"]["mode"], "yield");
    assert!(old.get("made").is_none());
    assert_eq!(run(with(cantilever(json!("PLA"), 3.0), json!({"made": "printed"})))["failure"]["mode"], "snap");
    let own = |strength: &str| {
        let r = run(cantilever(json!({"E": 2800, "nu": 0.4, strength: 65, "elongation": 6}), 3.0));
        assert_eq!(r["failure"]["mode"], "snap");
        r["failure"].clone()
    };
    assert_eq!(own("ultimate"), own("yield"));
}

#[test]
fn a_making_that_does_not_fit_says_why() {
    let why = |material: Value, extra: Value| error_of(&run(with(cantilever(material, 3.0), extra)));
    let metal = why(json!("PLA"), json!({"made": "metal"}));
    assert!(metal.contains("PLA does not fit") && metal.contains("steel S235, stainless steel 304"), "{metal}");
    let unnamed = why(Value::Null, json!({"made": "resin"}));
    assert!(unnamed.contains("name the material") && unnamed.contains("tough resin"), "{unnamed}");
    let solid = why(json!("PC"), json!({"made": "molded", "layers": [0, 0, 1]}));
    assert!(solid.contains("only a part printed in layers has layer lines"), "{solid}");
    let steel = why(json!("steel"), json!({"layers": [0, 0, 1]}));
    assert!(steel.contains("steel S235 does not fit, a part made as printed takes PLA"), "{steel}");
    assert!(why(json!("PLA"), json!({"made": "carved"})).contains("made must be printed, resin, molded or metal"));
    assert!(why(json!("PLA"), json!({"layers": [0, 0, 0]})).contains("the direction the layers stack in"));
    assert!(why(json!({"E": 2000, "nu": 0.3, "elongation": -1}), json!({})).contains("elongation must be a number"));
}
