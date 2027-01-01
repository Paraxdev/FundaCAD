use super::*;

fn wait(command: Value) -> Wait {
    Wait::read(&command, 1)
}

fn heard(w: &mut Wait, before: &Snapshot, now: &Snapshot) -> Option<String> {
    events(before, now).iter().any(|e| w.hear(e));
    w.done.clone().map(|(_, what)| what)
}

#[test]
fn a_tool_wait_ends_on_that_tool_only_in_any_language() {
    let tool = |name: &str, id: &str| Snapshot { tool: Some((name.into(), id.into())), ..Snapshot::default() };
    let none = Snapshot::default();
    for name in ["Fillet (F)", "Verrunden"] {
        let mut w = wait(json!({"until": "tool", "tool": "fillet"}));
        assert_eq!(heard(&mut w, &none, &tool("Extrude (E)", "extrude")), None);
        let what = heard(&mut w, &tool("Extrude (E)", "extrude"), &tool(name, "fillet"));
        assert_eq!(what, Some(format!("tool started: {name}")));
    }
}

#[test]
fn a_step_added_a_pick_and_a_typed_value_are_each_heard() {
    let was = Snapshot { features: vec![("f1".into(), "sketch".into())], ..Snapshot::default() };
    let mut now = was.clone();
    now.features.push(("f2".into(), "extrude".into()));
    let mut w = wait(json!({"until": ["next", "feature"]}));
    assert_eq!(heard(&mut w, &was, &now).as_deref(), Some("feature added: f2 (extrude)"));

    let picked = Snapshot { edges: 2, bodies: 1, ..was.clone() };
    let mut w = wait(json!({"until": "selection"}));
    assert_eq!(heard(&mut w, &was, &picked).as_deref(), Some("selection: 2 edges, 1 body"));
    assert_eq!(events(&picked, &was), vec![], "letting go of a pick is no pick");

    let typed = Snapshot { value: Some(("radius".into(), "4".into())), ..was.clone() };
    let mut w = wait(json!({"until": "value", "field": "Radius"}));
    assert_eq!(heard(&mut w, &was, &typed).as_deref(), Some("value typed: radius = 4"));
}

#[test]
fn a_wait_without_a_kind_waits_for_next() {
    let mut w = wait(json!({}));
    assert!(!w.hear(&Event::Tool("Fillet".into(), "fillet".into())));
    assert!(w.hear(&Event::Next));
}
