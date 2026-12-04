//! Face materials follow their faces through a real rebuild that renumbers them, as FundaCAD 1's faceRefs.ts does.

use fundacad_client::{Client, Event, Mesh, Options, WorkerCommand};
use fundacad_core::face_prints::{body_prints, follow};
use serde_json::{json, Map, Value};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

fn next_mesh(rx: &Receiver<Event>) -> Arc<Mesh> {
    loop {
        match rx.recv_timeout(Duration::from_secs(120)).expect("an event within two minutes") {
            Event::Mesh(m) => return m,
            Event::Failed { message, .. } => panic!("rebuild failed: {message}"),
            _ => {}
        }
    }
}

fn normal_of(print: &Value) -> [i64; 3] {
    let n = print["normal"].as_array().expect("a normal");
    [0, 1, 2].map(|a| n[a].as_f64().expect("a number").round() as i64)
}

#[test]
fn a_fillet_that_renumbers_faces_keeps_each_material_on_its_face_and_undo_brings_them_back() {
    let Ok(cmd) = WorkerCommand::locate() else {
        eprintln!("skipped: no fundacad-engine binary");
        return;
    };
    let boxed = json!({"features": [
        {"id": "bx", "type": "box", "length": 30, "width": 20, "height": 10},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 3, "bodies": ["body1"]},
    ]});
    let (client, rx) = Client::spawn(cmd, Options::default()).unwrap();
    client.load(boxed.as_object().unwrap().clone()).unwrap();
    let first = next_mesh(&rx);
    let body = first.bodies.iter().find(|b| b.id == "body1").expect("body1");
    let prints = body_prints(body.as_ref());
    let face = |n: [i64; 3]| prints.iter().position(|p| normal_of(p) == n).expect("a side with that normal");
    let dressed = [([-1, 0, 0], "m-red"), ([1, 0, 0], "m-blue"), ([0, 0, 1], "m-glass")];
    let materials: Map<String, Value> =
        dressed.iter().map(|(n, m)| (format!("body1#{}", face(*n)), json!(m))).collect();
    let start = follow(&materials, &Map::new(), &first.bodies, None);
    assert_eq!(start.prints.len(), 3);

    client
        .edit(|d| {
            let fillet = json!({"id": "soft", "type": "fillet", "radius": 2,
                "edges": {"kind": "edge", "by": "nearest", "point": [22, 6, 3], "body": "body1"}});
            d["features"].as_array_mut().unwrap().push(fillet);
            Ok(())
        })
        .unwrap();
    let filleted = next_mesh(&rx);
    let after = follow(&start.materials, &start.prints, &filleted.bodies, Some(&start.track));
    let worn = after.worn();
    assert_eq!(worn["body1"].len(), 3, "{:?}", after.materials);
    for (n, m) in dressed {
        let (key, _) = after.materials.iter().find(|(_, v)| *v == m).expect("still dressed");
        assert_eq!(normal_of(&after.prints[key]), n, "{m} at {key}");
    }
    let renumbered = after.materials.keys().filter(|k| !start.materials.contains_key(*k)).count();
    eprintln!("{renumbered} of 3 dressed faces took another number");

    client
        .edit(|d| {
            d["features"].as_array_mut().unwrap().pop();
            Ok(())
        })
        .unwrap();
    let undone = next_mesh(&rx);
    let back = follow(&after.materials, &after.prints, &undone.bodies, Some(&after.track));
    assert_eq!(back.materials, start.materials);
}
