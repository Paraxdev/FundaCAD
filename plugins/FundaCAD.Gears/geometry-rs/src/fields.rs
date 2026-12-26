//! The feature's own values, a missing one read as the form's default.

use serde_json::Value;

use crate::feature;
use crate::maths::Read;

pub struct Fields {
    raw: Value,
}

impl Fields {
    pub fn load() -> Result<Fields, String> {
        let raw = serde_json::from_str(&feature::definition()).map_err(|e| e.to_string())?;
        Ok(Fields { raw })
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.raw.get(key).filter(|v| !v.is_null())
    }

    /// The name body `key` was given with the step, `default` in one written without the app.
    pub fn body(&self, key: &str, default: &str) -> String {
        let named = self.get("bodyNames").and_then(|n| n.get(key)?.as_str());
        named.filter(|n| !n.trim().is_empty()).unwrap_or(default).to_owned()
    }

    /// How many selectors a pick field holds.
    pub fn picks(&self, key: &str) -> usize {
        match self.get(key) {
            None => 0,
            Some(Value::Array(a)) => a.len(),
            Some(_) => 1,
        }
    }
}

impl Read for Fields {
    fn num(&self, key: &str, default: f64) -> Result<f64, String> {
        self.get(key).map_or(Ok(default), |v| feature::number(&v.to_string()))
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool, String> {
        match self.get(key) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("{key} must be true or false")),
        }
    }

    /// One of `choices`, the first when the field is missing.
    fn choice(&self, key: &str, choices: &[&'static str]) -> Result<&'static str, String> {
        let Some(v) = self.get(key) else { return Ok(choices[0]) };
        let found = v.as_str().and_then(|s| choices.iter().find(|c| **c == s));
        found.copied().ok_or_else(|| format!("{key} must be one of {}", choices.join(", ")))
    }
}
