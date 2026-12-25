//! The running step's fields as a view event carries them, a bound one read from the document's parameters.

use serde_json::{Map, Value};

use crate::maths::Read;

pub struct Values {
    pub fields: Map<String, Value>,
    params: Map<String, Value>,
    /// The app's decimal mark.
    pub mark: String,
    /// The engine's last build of the step failed, which can be over the face it stands on.
    pub refused: bool,
}

impl Values {
    pub fn read(event: &Value) -> Option<Values> {
        let fields = event["feature"]["values"].as_object()?.clone();
        let mark = event["decimalMark"].as_str().unwrap_or(".").to_owned();
        let params = event["params"].as_object().cloned().unwrap_or_default();
        Some(Values { fields, params, mark, refused: !event["issue"].is_null() })
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.fields.get(key).filter(|v| !v.is_null())
    }
}

impl Read for Values {
    fn num(&self, key: &str, default: f64) -> Result<f64, String> {
        let bad = || format!("{key} is not a number");
        match self.get(key) {
            None => Ok(default),
            Some(Value::String(name)) => self.params.get(name).and_then(Value::as_f64).ok_or_else(bad),
            Some(v) => v.as_f64().ok_or_else(bad),
        }
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool, String> {
        self.get(key).map_or(Ok(default), |v| v.as_bool().ok_or_else(|| format!("{key} is not true or false")))
    }

    fn choice(&self, key: &str, choices: &[&'static str]) -> Result<&'static str, String> {
        let Some(v) = self.get(key) else { return Ok(choices[0]) };
        let found = v.as_str().and_then(|s| choices.iter().find(|c| **c == s));
        found.copied().ok_or_else(|| format!("{key} is not a known choice"))
    }
}
