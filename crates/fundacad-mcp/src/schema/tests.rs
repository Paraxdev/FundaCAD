//! `schema.json` is hand-written from `src/types.ts`, so this holds it to the engine: every documented type must
//! be one the document schema knows and every known type documented, or a new type ships silently.

use std::collections::BTreeSet;

use super as s;
use fundacad_core::schema::Feature;
use serde_json::Value;

/// Types a PLUGIN owns outright (docs/PLUGINS.md): unknown to the core schema, so not in `Feature::KNOWN`.
/// An entry claims this build ships that plugin, worth failing on if it stops being true.
const PLUGIN_TYPES: &[&str] = &[
    "beltPulley",
    "counterboreBridge",
    "elephantFootChamfer",
    "gear",
    "lipGroove",
    "organic",
    "printedBearing",
    "roofBridge",
    "sacrificialLayer",
    "screwBoss",
    "snapHook",
    "teardropHole",
    "texture",
    "threadRibs",
    "verticalFillet",
    "zipTieChannel",
];

fn documented() -> BTreeSet<String> {
    s::features().keys().cloned().collect()
}

fn buildable() -> BTreeSet<String> {
    Feature::KNOWN.iter().map(|s| (*s).to_string()).chain(PLUGIN_TYPES.iter().map(|s| (*s).to_string())).collect()
}

#[test]
fn every_documented_type_is_one_the_engine_handles() {
    let (doc, build) = (documented(), buildable());
    let unknown: Vec<&String> = doc.difference(&build).collect();
    assert!(unknown.is_empty(), "documented but not buildable: {unknown:?}");
}

#[test]
fn every_buildable_type_is_documented() {
    let (doc, build) = (documented(), buildable());
    let missing: Vec<&String> = build.difference(&doc).collect();
    assert!(
        missing.is_empty(),
        "the engine handles {missing:?} and the schema does not mention them, an agent reading \
         this schema cannot use them"
    );
}

#[test]
fn every_entry_has_a_summary_and_fields() {
    for (kind, e) in s::features() {
        assert!(e.get("summary").and_then(Value::as_str).is_some_and(|t| !t.is_empty()), "{kind}");
        assert!(e.get("fields").and_then(Value::as_object).is_some_and(|f| !f.is_empty()), "{kind}");
    }
}

#[test]
fn every_example_matches_its_own_type() {
    for (kind, e) in s::features() {
        let Some(ex) = e.get("example").filter(|v| !v.is_null()) else {
            continue;
        };
        assert_eq!(
            ex.get("type").and_then(Value::as_str),
            Some(kind.as_str()),
            "{kind} example says type {:?}",
            ex.get("type")
        );
        assert!(ex.get("id").and_then(Value::as_str).is_some_and(|i| !i.is_empty()), "{kind} example has no id");
        serde_json::to_string(ex).expect("it has to survive the wire");
    }
}

#[test]
fn the_examples_only_use_documented_fields() {
    // An example is the thing an agent copies, so a field in one that is not in
    // the field list is a field nobody can look up.
    for (kind, e) in s::features() {
        let Some(ex) = e.get("example").and_then(Value::as_object) else {
            continue;
        };
        let fields = e.get("fields").and_then(Value::as_object).expect("checked");
        let extra: Vec<&String> =
            ex.keys().filter(|k| !fields.contains_key(*k) && k.as_str() != "id" && k.as_str() != "type").collect();
        assert!(extra.is_empty(), "{kind} example uses undocumented fields {extra:?}");
    }
}

#[test]
fn the_overview_names_every_type() {
    let body = s::schema_text(None);
    for kind in s::features().keys() {
        assert!(body.contains(kind.as_str()), "{kind} is missing from the overview");
    }
    for name in s::sketch_entities().keys() {
        assert!(body.contains(name.as_str()), "sketch entity {name} is missing from the overview");
    }
}

#[test]
fn one_type_returns_its_own_detail() {
    let body = s::schema_text(Some("revolve"));
    assert!(body.contains("pitch") && body.to_lowercase().contains("thread"));
    assert!(body.contains("sketch"));
}

#[test]
fn every_pattern_says_it_can_repeat_features() {
    for kind in ["patternLinear", "patternCircular", "patternPath", "patternRect"] {
        let body = s::schema_text(Some(kind));
        assert!(body.contains("  features: optional list of feature ids"), "{kind}: {body}");
        assert!(body.contains("hole") && body.contains("cannot be patterned"), "{kind}: {body}");
    }
}

#[test]
fn every_pattern_lists_the_bodies_it_can_repeat() {
    for kind in ["patternLinear", "patternCircular", "patternPath", "patternRect"] {
        let body = s::schema_text(Some(kind));
        assert!(body.contains("  bodies: optional list of body ids"), "{kind}: {body}");
    }
}

#[test]
fn a_circular_pattern_says_how_to_place_its_axis() {
    let body = s::schema_text(Some("patternCircular"));
    assert!(body.contains("  axisRef: optional Selector"), "{body}");
    assert!(body.contains("\"origin\"") && body.contains("datumAxis"), "{body}");
    assert!(body.contains("{\"datum\": \"<id>\"}") && body.contains("never the bare id"), "{body}");
    assert!(body.contains("drawn from a corner"), "{body}");
}

#[test]
fn an_unknown_type_is_answered_with_the_list_rather_than_nothing() {
    let body = s::schema_text(Some("extrood"));
    assert!(body.contains("extrude") && body.contains("No feature type"));
}

#[test]
fn the_working_order_says_the_things_that_are_easy_to_get_wrong() {
    // Three facts that cost a build each to discover: Z is up, primitives are centred, body ids are not feature ids.
    let how = s::how_to();
    assert!(how.contains("Z is up"));
    assert!(how.contains("CENTERED ON THE ORIGIN"));
    assert!(how.contains("body1"));
}

#[test]
fn the_import_tool_still_says_what_to_do_when_there_is_no_path() {
    // The tool description is a literal and the refusals quote a constant, so the two can drift,
    // and the sentence that stops an agent modelling against a made up part must be in both.
    let tool = crate::server::FundaCad::with_link(crate::link::EngineLink::private());
    let router = tool.tools();
    let doc_import = router.iter().find(|t| t.name == "doc_import").expect("doc_import is offered");
    let description = doc_import.description.clone().unwrap_or_default();
    assert!(
        description.contains(crate::upload::ASK_FOR_A_PATH),
        "doc_import no longer says what to do when there is no path"
    );
}

#[test]
fn every_documented_field_of_a_core_type_is_one_the_feature_reads() {
    // A field the schema documents that the feature lacks is refused by feature_add. Each documented field is set to
    // null on the example, which a real field reads as absent and a missing one keeps as unread.
    for (kind, e) in s::features() {
        if !Feature::is_core_type(kind) {
            continue;
        }
        let Some(example) = e.get("example").and_then(Value::as_object) else {
            continue;
        };
        for field in e.get("fields").and_then(Value::as_object).expect("checked").keys() {
            let mut probe = example.clone();
            probe.entry(field.clone()).or_insert(Value::Null);
            let feature: Feature = serde_json::from_value(Value::Object(probe)).expect("a feature");
            assert!(
                !feature.unread_fields().contains(&field.as_str()),
                "{kind} documents `{field}`, which the feature does not read"
            );
        }
    }
}

#[test]
fn every_plugin_feature_type_is_listed_here() {
    // PLUGIN_TYPES is what the coverage tests above trust, so a plugin shipping a type it does not list fails here.
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut shipped = BTreeSet::new();
    for entry in std::fs::read_dir(&plugins).expect("the plugins directory") {
        let manifest = entry.expect("an entry").path().join("manifest.json");
        let Ok(text) = std::fs::read_to_string(&manifest) else { continue };
        let m: Value = serde_json::from_str(&text).expect("a manifest is JSON");
        for t in m.get("featureTypes").and_then(Value::as_array).into_iter().flatten() {
            shipped.insert(t.as_str().expect("a type name").to_string());
        }
    }
    let listed: BTreeSet<String> = PLUGIN_TYPES.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(shipped, listed);
}

#[test]
fn the_server_instructions_survive_a_host_that_keeps_2048_characters() {
    // Claude Code cuts server instructions off at 2048 characters.
    use crate::server::instructions_for;
    for live in [false, true] {
        let text = instructions_for(live);
        assert!(text.chars().count() <= 2048, "live={live}: {} characters", text.chars().count());
        for rule in [
            "Z is up",
            "CENTERED ON THE ORIGIN",
            "`move`",
            "body1",
            "ABOVE",
            "`targets`",
            "NAME",
            "`schema`",
            "`offset`",
            "`full`",
        ] {
            assert!(text.contains(rule), "live={live} lost {rule:?}");
        }
    }
    assert!(instructions_for(true).starts_with("YOU ARE EDITING A DOCUMENT SOMEONE HAS OPEN"));
}

#[test]
fn a_type_quotes_a_shared_note_by_its_first_line_and_the_lines_naming_it() {
    let operation = s::common()["operation"].as_str().expect("a shared note");
    let first = operation.lines().next().expect("a first line");
    let one = s::schema_text(Some("box"));
    assert!(one.contains(first) && !one.contains(operation), "{one}");
    assert!(one.contains("The rest of `operation` is under Shared types in `schema` with no type"), "{one}");
    assert!(!one.contains("bounding boxes"), "a line that only says boxes was kept for box: {one}");
    let extrude = s::schema_text(Some("extrude"));
    assert!(extrude.contains("On extrude and sweep `operation` is REQUIRED"), "{extrude}");
    let rib = s::schema_text(Some("rib"));
    for said in ["  kind:", "  thickness:", "  depth:", "  flip:", "  side:", "  body:", "  curves:"] {
        assert!(rib.contains(said), "{said} is not in {rib}");
    }
    let overview = s::schema_text(None);
    assert!(overview.contains("rib"));
    assert!(overview.contains(operation) && overview.contains(s::common()["targets"].as_str().expect("shared")));
    assert!(one.len() < 1100, "schema box is {} bytes", one.len());
}

#[test]
fn the_tool_list_has_no_space_runs_no_empty_required_and_stays_small() {
    let tools = crate::server::FundaCad::with_link(crate::link::EngineLink::private()).with_ui().tools();
    let mut total = 0;
    for tool in &tools {
        let json = serde_json::to_string(tool).expect("a tool serialises");
        total += json.len();
        assert!(!json.contains("      "), "{}: a run of spaces, a lost line continuation", tool.name);
        let required = tool.input_schema.get("required");
        assert!(required.is_none_or(|r| r.as_array().is_some_and(|a| !a.is_empty())), "{}", tool.name);
        if tool.name == "stress" {
            assert!(json.len() < 6300, "stress is {} bytes", json.len());
        }
    }
    assert!(total < 47400, "tools/list is {total} bytes");
}

#[test]
fn material_patterns_are_read_from_schema_and_stay_out_of_the_tool_list() {
    let tools = crate::server::FundaCad::with_link(crate::link::EngineLink::private()).tools();
    let set = tools.iter().find(|t| t.name == "material_set").expect("material_set");
    let fields = set.input_schema["properties"].as_object().expect("the fields").clone();
    let set = serde_json::to_string(set).expect("a tool serialises");
    assert!(set.contains("schema(\\\"material\\\")"), "{set}");
    assert!(!set.contains("colorramp") && !set.contains("voronoi"), "{set}");

    let text = s::schema_text(Some("material"));
    let words = crate::materials::NODE_TYPES.iter().chain(&crate::materials::SURFACE_KINDS);
    for word in words {
        assert!(text.contains(word), "{word} is missing: {text}");
    }
    for (field, _) in fields.iter().filter(|(_, v)| v.get("description").is_none()) {
        assert!(text.contains(&format!("  {field}: ")), "{field} is explained nowhere: {text}");
    }
    let (_, example) = text.split_once("Example:").expect("an example");
    let args = serde_json::from_str::<Value>(example.trim()).expect("the example is JSON");
    let mut doc = crate::model::new_document();
    let done = crate::materials_doc::set(&mut doc, args.as_object().expect("the arguments")).expect("accepted");
    assert_eq!(done.notes, Vec::<String>::new(), "the example is taken as written");
    assert_eq!(done.material["surfaceGraph"], args["surfaceGraph"]);
}

#[test]
fn a_tool_that_folds_or_pages_says_in_its_description_how_to_ask_for_more() {
    let tools = crate::server::FundaCad::with_link(crate::link::EngineLink::private()).tools();
    let mut checked = 0;
    for tool in &tools {
        let description = tool.description.clone().unwrap_or_default();
        let properties = tool.input_schema.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
        for arg in ["limit", "offset", "full", "outline"] {
            if properties.contains_key(arg) {
                checked += 1;
                assert!(
                    description.contains(&format!("`{arg}`")),
                    "{} takes {arg} and its description never says so",
                    tool.name
                );
            }
        }
    }
    assert!(checked >= 15, "only {checked} paging arguments found");
}
