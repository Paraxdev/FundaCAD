use serde_json::json;

use super::{legend_ends, value_range, Colours, Deform, Drawn};

#[test]
fn the_legend_reads_a_tiny_minimum_as_zero() {
    assert_eq!(legend_ends((0.004, 15.17)), ["0".to_string(), "15.17".to_string()]);
    assert_eq!(legend_ends((2.5, 15.17)), ["2.5".to_string(), "15.17".to_string()]);
}

#[test]
fn the_range_skips_what_is_not_finite() {
    assert_eq!(value_range(&[3., f64::NAN, 1., 7.]), (1., 7.));
    assert_eq!(value_range(&[]), (0., 0.));
}

#[test]
fn a_reply_with_a_surface_shows_its_colours_bent() {
    let reply = json!({
        "body": "body1",
        "surface": {
            "positions": [0, 0, 0, 30, 40, 0, 0, 40, 0],
            "indices": [0, 1, 2],
            "vonMises": [0, 5, 10],
            "displacement": [0, 0, 0, 0, 0, 0.5, 0, 0, 0],
        },
    });
    let d = Drawn::from_reply(reply.as_object().unwrap());
    assert_eq!(d.colours, Colours::Shown);
    assert_eq!(d.body, "body1");
    assert_eq!(d.legend, (0., 10.));
    assert_eq!(d.deform, Some(Deform { scale: 5., max: 20. }));
    assert!(d.mesh.is_some());
}

#[test]
fn a_reply_without_a_surface_draws_nothing() {
    let d = Drawn::from_reply(json!({"body": "body1"}).as_object().unwrap());
    assert_eq!(d.colours, Colours::None);
    assert!(d.mesh.is_none() && d.deform.is_none());
    let flat = json!({"surface": {"positions": [0, 0, 0], "indices": [0, 0, 0], "vonMises": [1]}});
    let d = Drawn::from_reply(flat.as_object().unwrap());
    assert_eq!(d.colours, Colours::Shown);
    assert!(d.deform.is_none());
}

#[test]
fn the_weak_spot_sits_on_the_corner_nearest_the_peak() {
    let reply = json!({
        "body": "body1",
        "maxVonMises": {"value": 10, "at": [0.1, 39.8, 0]},
        "surface": {"positions": [0, 0, 0, 30, 40, 0, 0, 40, 0], "indices": [0, 1, 2], "vonMises": [0, 5, 10]},
    });
    let d = Drawn::from_reply(reply.as_object().unwrap());
    let weak = d.weak.unwrap();
    let k = weak.weights.iter().position(|w| *w == 1.).unwrap();
    assert_eq!(d.mesh.as_ref().unwrap().indices[weak.tri as usize * 3 + k], 2);
    let d = Drawn::from_reply(json!({"surface": reply["surface"].clone()}).as_object().unwrap());
    assert!(d.weak.is_none());
}
