//! The document model. Above all, a REFUSED edit changes nothing, or an agent debugs a document it did not write.

use super as m;
use serde_json::{json, Value};

fn doc_with(features: &[Value]) -> m::Doc {
    let mut d = m::new_document();
    for f in features {
        m::add_feature(&mut d, f, None).expect("the fixtures are well formed");
    }
    d
}

fn params(d: &m::Doc) -> Value {
    d.get("parameters").cloned().unwrap_or(Value::Null)
}

mod edits;
mod parameters;
mod validation;
