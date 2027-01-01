use serde_json::json;

use super::{apply, text_of, ROWS};
use crate::viewport::props::{self, Prop, KEY};

fn ball() -> Prop {
    let d = json!({KEY: [{"id": "prop-1", "kind": "sphere", "position": [1, 2, 3], "size": [4, 5, 6]}]});
    props::find(d.as_object(), "prop-1").unwrap()
}

#[test]
fn a_typed_value_lands_in_its_own_field() {
    let p = ball();
    for (what, typed) in [("position2", "-7.5"), ("turn0", "30"), ("size1", "12")] {
        let next = apply(&p, what, typed).unwrap();
        assert_eq!(text_of(&next, what), typed);
        for (row, ..) in ROWS {
            for other in (0..3).map(|k| format!("{row}{k}")).filter(|o| o != what) {
                assert_eq!(text_of(&next, &other), text_of(&p, &other), "{what} leaves {other}");
            }
        }
    }
}

#[test]
fn a_value_that_cannot_be_used_says_why() {
    let p = ball();
    assert!(apply(&p, "size0", "wide").unwrap_err().contains("wide"));
    assert!(apply(&p, "size0", "0").unwrap_err().contains("0.1"));
    assert!(apply(&p, "size0", "-4").unwrap_err().contains("0.1"));
    assert!(apply(&p, "position1", "1e9").unwrap_err().contains("1000000"));
    assert!(apply(&p, "position1", "0").is_ok());
}
