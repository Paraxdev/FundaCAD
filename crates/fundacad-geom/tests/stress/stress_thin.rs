//! Parts with walls about one element thick under the automatic element size: a thin plate with four hollow
//! standoffs, held on a side or inside two bores and pushed on two standoff tops.

use fundacad_geom::builder::NoWatch;
use fundacad_geom::fem::adapt::{elements_in_compact_memory, release_compact_seconds, release_seconds};
use fundacad_geom::stress::{stress_result_with, StressLimits, FINER_MAX_ELEMENTS, MAX_ELEMENTS};
use fundacad_isolated_test::isolated_test as test;
use fundacad_protocol::JobResult;
use serde_json::{json, Value};

const LENGTH: f64 = 66.0;
const WIDTH: f64 = 52.0;
const PLATE: f64 = 2.0;
const OUTER: f64 = 3.0;
const BORE: f64 = 1.7;
const HEIGHT: f64 = 8.0;
const AT: [[f64; 2]; 4] = [[-29.0, -21.0], [29.0, -21.0], [29.0, 21.0], [-29.0, 21.0]];

fn json_of(r: JobResult) -> Value {
    match r {
        JobResult::Json(m) => Value::Object(m),
        _ => panic!("expected a JSON result"),
    }
}

fn run(req: Value) -> Value {
    let Value::Object(m) = req else { panic!("a request is an object") };
    json_of(stress_result_with(&m, &NoWatch, &StressLimits { refine_seconds: f64::INFINITY, ..Default::default() }))
}

/// A plate centred on the origin from z = -1 to 1, with four tubes standing on it to z = HEIGHT and bored through
/// the plate.
fn standoff_plate() -> Value {
    let mut features = vec![json!({"id": "plate", "type": "box", "length": LENGTH, "width": WIDTH, "height": PLATE})];
    for (i, [x, y]) in AT.iter().enumerate() {
        let body = format!("body{}", i + 2);
        features.push(json!({"id": format!("s{i}"), "type": "cylinder", "radius": OUTER, "height": HEIGHT}));
        features.push(
            json!({"id": format!("sm{i}"), "type": "move", "dx": x, "dy": y, "dz": HEIGHT / 2.0, "bodies": [body]}),
        );
    }
    features.push(json!({"id": "join", "type": "boolean", "operation": "union", "target": "body1",
        "tools": ["body2", "body3", "body4", "body5"]}));
    for (i, [x, y]) in AT.iter().enumerate() {
        let body = format!("body{}", i + 6);
        features.push(json!({"id": format!("b{i}"), "type": "cylinder", "radius": BORE, "height": 3.0 * HEIGHT}));
        features.push(json!({"id": format!("bm{i}"), "type": "move", "dx": x, "dy": y, "bodies": [body]}));
    }
    features.push(json!({"id": "bore", "type": "boolean", "operation": "subtract", "target": "body1",
        "tools": ["body6", "body7", "body8", "body9"]}));
    json!({ "features": features })
}

fn nearest(p: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "nearest", "point": p})
}

fn top(i: usize) -> Value {
    nearest([AT[i][0] + 0.5 * (OUTER + BORE), AT[i][1], HEIGHT])
}

fn with_bore(mut doc: Value, bore: f64) -> Value {
    for f in doc["features"].as_array_mut().unwrap() {
        if f["type"] == "cylinder" && f["id"].as_str().is_some_and(|i| i.starts_with('b')) {
            f["radius"] = json!(bore);
        }
    }
    doc
}

fn bore(i: usize) -> Value {
    nearest([AT[i][0] + BORE, AT[i][1], HEIGHT / 2.0])
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn vec3(v: &Value) -> [f64; 3] {
    std::array::from_fn(|k| num(&v[k]))
}

fn sane(r: &Value) {
    assert!(r.get("error").is_none(), "{}", r["error"]);
    let peak = num(&r["maxVonMises"]["value"]);
    let moved = num(&r["maxDisplacement"]["value"]);
    assert!(peak.is_finite() && peak > 0.0, "{peak}");
    assert!(moved.is_finite() && moved > 0.0, "{moved}");
    assert!(num(&r["mesh"]["elements"]) <= MAX_ELEMENTS as f64, "{}", r["mesh"]);
    let warnings = r["warnings"].as_array().map_or(&[][..], |w| w.as_slice());
    assert!(!warnings.iter().any(|w| w.as_str().is_some_and(|w| w.contains("grew"))), "{warnings:?}");
    let applied = vec3(&r["applied"]);
    let reaction = vec3(&r["reaction"]);
    let size = applied.iter().map(|v| v * v).sum::<f64>().sqrt();
    for k in 0..3 {
        assert!((applied[k] + reaction[k]).abs() < 1e-6 * size, "{applied:?} vs {reaction:?}");
    }
}

#[test]
fn a_plate_held_on_its_side_and_pushed_on_two_standoffs_meshes_by_itself() {
    sane(&run(json!({
        "document": standoff_plate(), "body": "body1",
        "fixed": [nearest([-LENGTH / 2.0, 0.0, 0.0])],
        "loads": [{"faces": [top(1), top(2)], "force": [0, 0, -20]}],
        "material": "PLA",
    })));
}

#[test]
fn a_plate_held_in_two_bores_and_pushed_on_the_other_standoffs_meshes_by_itself() {
    sane(&run(json!({
        "document": standoff_plate(), "body": "body1",
        "fixed": [bore(0), bore(3)],
        "loads": [{"faces": [top(1), top(2)], "force": [0, 0, -20]}],
        "material": "PLA",
    })));
}

const BLOCK: [f64; 3] = [20.0, 20.0, 20.0];
const RIB: f64 = 1.0;
const RISE: f64 = 1.0;
// A fixed face needs two rows of nodes to stop the body turning, so it comes back at a wider rib than a load does.
const HELD_RIB: f64 = 1.2;

/// A block with one low narrow rib across its top, so the top of the rib is a small face on a coarse mesh.
fn ribbed_block(rib: f64) -> Value {
    json!({ "features": [
        {"id": "block", "type": "box", "length": BLOCK[0], "width": BLOCK[1], "height": BLOCK[2]},
        {"id": "rib", "type": "box", "length": rib, "width": BLOCK[1], "height": 2.0 * RISE},
        {"id": "ribm", "type": "move", "dz": BLOCK[2] / 2.0, "bodies": ["body2"]},
        {"id": "join", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]},
    ]})
}

fn rib_top() -> Value {
    nearest([0.0, 0.0, BLOCK[2] / 2.0 + RISE])
}

#[test]
fn a_narrow_loaded_face_gets_a_finer_mesh_by_itself() {
    sane(&run(json!({
        "document": ribbed_block(RIB), "body": "body1",
        "fixed": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])],
        "loads": [{"faces": [rib_top()], "force": [0, 0, -20]}],
        "material": "PLA",
    })));
}

#[test]
fn a_narrow_fixed_face_gets_a_finer_mesh_by_itself() {
    sane(&run(json!({
        "document": ribbed_block(HELD_RIB), "body": "body1",
        "fixed": [rib_top()],
        "loads": [{"faces": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])], "force": [0, 0, -20]}],
        "material": "PLA",
    })));
}

#[test]
fn a_narrow_fixed_face_beside_a_wide_one_gets_a_finer_mesh_by_itself() {
    let r = run(json!({
        "document": ribbed_block(RIB), "body": "body1",
        "fixed": [rib_top(), nearest([0.0, 0.0, -BLOCK[2] / 2.0])],
        "loads": [{"faces": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])], "force": [0, 0, -20]}],
        "material": "PLA",
    }));
    sane(&r);
    let warnings = r["warnings"].as_array().map_or(&[][..], |w| w.as_slice());
    assert!(!warnings.iter().any(|w| w.as_str().is_some_and(|w| w.contains("got no elements"))), "{warnings:?}");
}

#[test]
fn a_face_held_on_a_narrow_rib_of_a_large_block_solves_within_the_usual_elements() {
    let req = json!({
        "document": {"features": [
            {"id": "block", "type": "box", "length": 40, "width": 40, "height": 40},
            {"id": "rib", "type": "box", "length": 2, "width": 20, "height": 2},
            {"id": "ribm", "type": "move", "dz": 20, "dx": 5, "bodies": ["body2"]},
            {"id": "join", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]},
        ]},
        "body": "body1", "material": "PLA", "refine": "off",
        "fixed": [nearest([5.0, 0.0, 21.0])],
        "loads": [{"faces": [nearest([-20.0, 0.0, 0.0])], "force": [0, 0, -20]}],
    });
    let r = run(req.clone());
    sane(&r);
    assert!(num(&r["mesh"]["elements"]) < 30_000.0, "{}", r["mesh"]);
    assert!(r == run(req), "the graded study changed on the second run");
}

#[test]
fn an_asked_size_that_loses_a_narrow_face_stays_refused() {
    let r = run(json!({
        "document": ribbed_block(RIB), "body": "body1", "size": 3.0,
        "fixed": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])],
        "loads": [{"faces": [rib_top()], "force": [0, 0, -20]}],
        "material": "PLA",
    }));
    assert!(r["error"]["message"].as_str().is_some_and(|m| m.contains("got no elements")), "{r}");
    assert!(r["error"].get("finer").is_none(), "{r}");
}

fn run_within(req: Value, limits: StressLimits) -> Value {
    let Value::Object(m) = req else { panic!("a request is an object") };
    json_of(stress_result_with(&m, &NoWatch, &limits))
}

fn plate_on_its_side() -> Value {
    json!({
        "document": standoff_plate(), "body": "body1",
        "fixed": [nearest([-LENGTH / 2.0, 0.0, 0.0])],
        "loads": [{"faces": [top(1), top(2)], "force": [0, 0, -20]}],
        "material": "PLA",
    })
}

fn asking(mut req: Value) -> Value {
    req["finer"] = json!(true);
    req
}

fn assert_finer_answer(r: &Value, elements: std::ops::Range<f64>) {
    let finer = &r["error"]["finer"];
    assert!(finer.is_object(), "{r}");
    assert!(elements.contains(&num(&finer["elements"])), "{r}");
    assert!(num(&finer["seconds"]) >= 1.0, "{r}");
}

fn no_time_limit() -> StressLimits {
    StressLimits { refine_seconds: f64::INFINITY, retry_seconds: f64::INFINITY, ..Default::default() }
}

#[test]
fn fine_retries_as_far_as_standard_but_an_asked_limit_alone_holds() {
    let mut limited = plate_on_its_side();
    limited["maxElements"] = json!(35_000);
    assert_finer_answer(&run(limited.clone()), 35_000.0..90_000.0);
    limited["refine"] = json!("fine");
    let r = run(limited);
    sane(&r);
    assert!(num(&r["mesh"]["elements"]) > 35_000.0, "{}", r["mesh"]);
}

#[test]
fn a_wall_past_the_element_limit_answers_with_a_finer_run() {
    let r = run_within(plate_on_its_side(), StressLimits { auto_elements: 30_000, ..no_time_limit() });
    assert_finer_answer(&r, 30_000.0..60_000.0);
}

#[test]
fn a_wall_past_the_time_limit_answers_with_a_finer_run() {
    let r = run_within(plate_on_its_side(), StressLimits { retry_seconds: 1.0, ..no_time_limit() });
    assert_finer_answer(&r, 30_000.0..60_000.0);
}

#[test]
fn a_mesh_past_the_memory_limit_answers_with_a_finer_run() {
    let r = run_within(plate_on_its_side(), StressLimits { memory_cap: 1 << 20, ..no_time_limit() });
    assert!(r["error"]["message"].as_str().is_some_and(|m| m.contains("memory")), "{r}");
    assert_finer_answer(&r, 30_000.0..60_000.0);
}

#[test]
fn asking_for_the_finer_run_lifts_the_element_and_memory_limits_once() {
    let limits = StressLimits { auto_elements: 30_000, memory_cap: 1 << 20, ..no_time_limit() };
    sane(&run_within(asking(plate_on_its_side()), limits));
}

#[test]
fn a_finer_run_past_its_own_memory_limit_is_a_plain_refusal() {
    let limits = StressLimits { memory_cap: 1 << 20, finer_memory_cap: 1 << 20, ..no_time_limit() };
    for req in [plate_on_its_side(), asking(plate_on_its_side())] {
        let r = run_within(req, limits);
        assert!(r["error"]["message"].as_str().is_some_and(|m| m.contains("memory")), "{r}");
        assert!(r["error"].get("finer").is_none(), "{r}");
    }
}

#[test]
fn a_part_too_thin_for_the_finer_limit_gets_no_button() {
    let mut doc = standoff_plate();
    let features = doc["features"].as_array_mut().unwrap();
    for f in features.iter_mut().filter(|f| f["id"].as_str().is_some_and(|i| i.starts_with('b'))) {
        if f["type"] == "cylinder" {
            f["radius"] = json!(OUTER - 0.2);
        }
    }
    let mut req = plate_on_its_side();
    req["document"] = doc;
    let r = run_within(req, no_time_limit());
    assert!(r["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{r}");
    assert!(r["error"].get("finer").is_none(), "{r}");
}

#[test]
fn a_face_narrower_than_the_finest_mesh_answers_with_a_finer_run() {
    let r = run_within(
        json!({
            "document": ribbed_block(1.25), "body": "body1", "maxElements": 8000,
            "fixed": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])],
            "loads": [{"faces": [rib_top()], "force": [0, 0, -20]}],
            "material": "PLA",
        }),
        no_time_limit(),
    );
    assert!(r["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{r}");
    assert_finer_answer(&r, 8_000.0..FINER_MAX_ELEMENTS as f64);
}

#[test]
fn a_wall_that_stops_the_run_is_named_with_its_thickness_and_place() {
    let r = run_within(plate_on_its_side(), StressLimits { auto_elements: 30_000, ..no_time_limit() });
    let message = r["error"]["message"].as_str().unwrap_or_else(|| panic!("{r}"));
    let (_, words) = message.split_once("the thinnest wall is about 1.3 mm thick, near (").unwrap_or(("", ""));
    let (place, unit) = words.split_once(')').unwrap_or_else(|| panic!("{message}"));
    assert_eq!(unit, " mm", "{message}");
    let place: Vec<f64> = place.split(", ").map(|n| n.parse().unwrap_or_else(|_| panic!("{message}"))).collect();
    let on_a_tube = AT.iter().any(|[x, y]| {
        let from_axis = (place[0] - x).hypot(place[1] - y);
        from_axis > BORE - 0.1 && from_axis < OUTER + 0.1
    });
    assert!(on_a_tube, "{message}");
}

#[test]
fn a_mesh_past_the_memory_limit_is_priced_as_a_compact_part() {
    let r = run_within(plate_on_its_side(), StressLimits { memory_cap: 1 << 20, ..no_time_limit() });
    let finer = &r["error"]["finer"];
    let plain = release_seconds(num(&finer["elements"]) as usize);
    assert!(num(&finer["seconds"]) >= 1.5 * plain, "{r}");
}

/// The same plate meshed evenly at 0.95 mm, 195365 elements, which a strip of it shows to have settled.
const WIDE_PLATE_MOVES: f64 = 30.13;

#[test]
fn walls_of_1_2_mm_get_small_elements_alone() {
    let mut req = wide_plate_with_walls(1.2);
    req["refine"] = json!("off");
    let r = run(req);
    sane(&r);
    assert!(num(&r["mesh"]["elements"]) < 50_000.0, "{}", r["mesh"]);
    let moved = num(&r["maxDisplacement"]["value"]);
    assert!((moved / WIDE_PLATE_MOVES - 1.0).abs() < 0.05, "{moved}");
}

/// A steel tube with outer radius 5 and 1 mm walls, 60 mm up from a thick block.
fn tube_on_a_block() -> Value {
    json!({
        "document": {"features": [
            {"id": "block", "type": "box", "length": 30.0, "width": 30.0, "height": 20.0},
            {"id": "blockm", "type": "move", "dz": -10.0, "bodies": ["body1"]},
            {"id": "tube", "type": "cylinder", "radius": 5.0, "height": 62.0},
            {"id": "tubem", "type": "move", "dz": 29.0, "bodies": ["body2"]},
            {"id": "join", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]},
            {"id": "bore", "type": "cylinder", "radius": 4.0, "height": 60.0},
            {"id": "borem", "type": "move", "dz": 30.0, "bodies": ["body3"]},
            {"id": "cut", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body3"]},
        ]},
        "body": "body1", "refine": "off", "material": "steel",
        "fixed": [nearest([0.0, 0.0, -20.0])],
        "loads": [{"faces": [nearest([4.5, 0.0, 60.0])], "force": [10, 0, 0]}],
    })
}

#[test]
fn a_thin_tube_on_a_thick_block_bends_as_a_beam() {
    let r = run(tube_on_a_block());
    sane(&r);
    let (force, long, e, nu) = (10.0, 60.0, 210_000.0, 0.3);
    let pi = std::f64::consts::PI;
    let bending = force * long * long * long / (3.0 * e * pi / 4.0 * (5f64.powi(4) - 4f64.powi(4)));
    let shear = force * long * 2.0 * (1.0 + nu) / (e * 0.53 * pi * 9.0);
    // The block gives way under the root as a half space does under a stiff disk.
    let root = 0.75 * (1.0 - nu * nu) * force * long * long / (e * 5f64.powi(3));
    let beam = bending + shear + root;
    let moved = num(&r["maxDisplacement"]["value"]);
    assert!((moved / beam - 1.0).abs() < 0.05, "{moved} against {beam}");
}

#[test]
fn a_part_thin_all_over_keeps_the_even_mesh() {
    let sheet_box = json!({
        "document": {"features": [
            {"id": "outside", "type": "box", "length": 60.0, "width": 50.0, "height": 40.0},
            {"id": "inside", "type": "box", "length": 57.0, "width": 47.0, "height": 40.0},
            {"id": "insidem", "type": "move", "dz": 1.5, "bodies": ["body2"]},
            {"id": "cut", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
        ]},
        "body": "body1", "refine": "off", "material": "PLA",
        "fixed": [nearest([0.0, 0.0, -20.0])],
        "loads": [{"faces": [nearest([30.0, 0.0, 0.0])], "force": [-20, 0, 0]}],
    });
    let wedge = json!({
        "document": {"features": [
            {"id": "s", "type": "sketch", "plane": "XZ", "entities": [
                {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
                {"id": "b", "type": "line", "x1": 40, "y1": 0, "x2": 0, "y2": 12},
                {"id": "c", "type": "line", "x1": 0, "y1": 12, "x2": 0, "y2": 0}]},
            {"id": "e", "type": "extrude", "sketch": "s", "distance": 20, "operation": "new"},
        ]},
        "body": "body1", "refine": "off", "material": "PLA",
        "fixed": [{"kind": "face", "by": "normal", "dir": [-1, 0, 0]}],
        "loads": [{"faces": [{"kind": "face", "by": "normal", "dir": [0, 0, -1]}], "force": [0, 0, 20]}],
    });
    for (req, size, elements) in [(sheet_box, 1.65, 65_014.0), (wedge, 1.1879, 38_029.0)] {
        let r = run(req);
        sane(&r);
        assert_eq!((num(&r["mesh"]["size"]), num(&r["mesh"]["elements"])), (size, elements), "{}", r["mesh"]);
    }
}

fn wide_plate_with_walls(wall: f64) -> Value {
    let mut doc = with_bore(standoff_plate(), OUTER - wall);
    doc["features"][0]["length"] = json!(100.0);
    doc["features"][0]["width"] = json!(60.0);
    let mut req = plate_on_its_side();
    req["document"] = doc;
    req["fixed"] = json!([nearest([-50.0, 0.0, 0.0])]);
    req
}

// The solver asked 14.5 GB of this part at 338650 even elements, with 8 GiB to give.
#[test]
fn a_wall_too_costly_to_mesh_evenly_fits_and_gets_a_finer_offer_when_limited() {
    let mut req = wide_plate_with_walls(0.8);
    req["refine"] = json!("off");
    let limited = run_within(req.clone(), StressLimits { auto_elements: 30_000, ..no_time_limit() });
    let r = run(req);
    sane(&r);
    assert_eq!(num(&limited["error"]["finer"]["elements"]), num(&r["mesh"]["elements"]));
}

#[test]
fn a_wall_the_lifted_memory_cannot_hold_gets_no_button() {
    let r = run_within(wide_plate_with_walls(0.3), StressLimits { auto_elements: 30_000, ..no_time_limit() });
    let message = r["error"]["message"].as_str().unwrap_or_else(|| panic!("{r}"));
    assert!(message.contains("the thinnest wall is about 0.30 mm thick"), "{r}");
    assert!(r["error"].get("finer").is_none(), "{r}");
}

#[test]
fn a_wall_that_less_free_memory_cannot_hold_gets_no_button() {
    let limits = StressLimits { auto_elements: 30_000, finer_memory_cap: 1 << 29, ..no_time_limit() };
    let r = run_within(plate_on_its_side(), limits);
    assert!(r["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{r}");
    assert!(r["error"].get("finer").is_none(), "{r}");
}

/// A solid block loaded on a bevel narrower than its elements, so a face is lost with no wall to blame.
fn load_on_a_narrow_bevel() -> Value {
    const BEVEL: f64 = 0.1;
    let [_, y, z] = BLOCK.map(|side| side / 2.0);
    json!({
        "document": {"features": [
            {"id": "block", "type": "box", "length": BLOCK[0], "width": BLOCK[1], "height": BLOCK[2]},
            {"id": "bevel", "type": "chamfer", "distance": BEVEL,
             "edges": [{"kind": "edge", "by": "nearest", "point": [0.0, -y, z]}]},
        ]},
        "body": "body1",
        "fixed": [nearest([0.0, 0.0, -z])],
        "loads": [{"faces": [nearest([0.0, BEVEL / 2.0 - y, z - BEVEL / 2.0])], "force": [0, 0, -20]}],
        "material": "PLA",
    })
}

#[test]
fn a_lost_face_with_no_wall_is_quoted_as_a_solid_part() {
    let mut study = load_on_a_narrow_bevel();
    study["maxElements"] = json!(8000);
    let r = run_within(study, no_time_limit());
    assert_finer_answer(&r, 8_000.0..30_000.0);
    let elements = num(&r["error"]["finer"]["elements"]) as usize;
    assert_eq!(num(&r["error"]["finer"]["seconds"]), release_compact_seconds(elements).ceil(), "{r}");
}

// 1 GiB holds about 46000 elements of a thin walled part and 22000 of a solid one.
#[test]
fn a_lost_face_with_no_wall_gets_no_button_when_a_solid_part_would_not_fit() {
    let limits = StressLimits { auto_elements: 30_000, finer_memory_cap: 1 << 30, ..no_time_limit() };
    let r = run_within(load_on_a_narrow_bevel(), limits);
    assert!(r["error"]["message"].as_str().is_some_and(|m| m.contains("got no elements")), "{r}");
    assert!(r["error"].get("finer").is_none(), "{r}");
}

#[test]
fn the_memory_a_solid_part_asks_is_what_its_price_says() {
    let mut study = load_on_a_narrow_bevel();
    study["fixed"] = json!([nearest([0.0, 0.0, -BLOCK[2] / 2.0])]);
    study["loads"] = json!([{"faces": [nearest([0.0, 0.0, BLOCK[2] / 2.0])], "force": [0, 0, -20]}]);
    study["refine"] = json!("off");
    for elements in [30_000, 60_000, 100_000] {
        study["maxElements"] = json!(elements);
        let r = run_within(study.clone(), StressLimits { memory_cap: 1 << 20, ..no_time_limit() });
        let message = r["error"]["message"].as_str().unwrap_or_else(|| panic!("{r}"));
        let words: Vec<&str> = message.split_whitespace().collect();
        let meshed: f64 = words[words.iter().position(|w| *w == "of").unwrap() + 1].parse().unwrap();
        let gb: f64 = words[words.iter().position(|w| *w == "about").unwrap() + 1].parse().unwrap();
        let said = elements_in_compact_memory((gb * 1e9) as u64) as f64;
        assert!((said / meshed - 1.0).abs() < 0.25, "{meshed} elements: {gb} GB holds {said}");
    }
}

#[test]
fn a_held_face_no_mesh_within_the_limit_carries_stays_on_the_first_mesh_with_its_warning() {
    let study = |fixed: Value| {
        run(json!({
            "document": ribbed_block(0.1), "body": "body1", "fixed": fixed,
            "loads": [{"faces": [nearest([-BLOCK[0] / 2.0, 0.0, 0.0])], "force": [0, 0, -20]}],
            "material": "PLA", "refine": "off",
        }))
    };
    let wide = nearest([0.0, 0.0, -BLOCK[2] / 2.0]);
    let warned = study(json!([rib_top(), wide.clone()]));
    assert!(warned["warnings"].to_string().contains("got no elements"), "{warned}");
    let carried = study(json!([wide]));
    for field in ["size", "nodes", "elements"] {
        assert_eq!(warned["mesh"][field], carried["mesh"][field], "{field}");
    }
}

#[test]
fn the_finer_offer_counts_the_elements_of_the_graded_run() {
    let limits = || StressLimits { auto_elements: 30_000, ..no_time_limit() };
    let mut req = wide_plate_with_walls(1.2);
    req["refine"] = json!("off");
    let offered = run_within(req.clone(), limits());
    let taken = run_within(asking(req), limits());
    sane(&taken);
    let count = num(&taken["mesh"]["elements"]);
    assert!(count > 30_000.0 && count < 50_000.0, "{count}");
    assert_eq!(num(&offered["error"]["finer"]["elements"]), count);
    assert_eq!(num(&offered["error"]["finer"]["seconds"]), release_seconds(count as usize).ceil());
}
