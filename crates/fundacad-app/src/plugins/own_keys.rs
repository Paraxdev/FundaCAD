//! The keys a manifest asks for on its plugin's commands, `contributes.keys`.

#[cfg(test)]
#[path = "own_keys_tests.rs"]
mod tests;

use serde_json::Value;

use crate::commands::keys::Combo;
use crate::i18n::tr;

const FIELD: &str = "contributes.keys";
/// As many as a plugin may register commands.
const MAX_KEYS: usize = 64;

/// The entries that read, what is wrong with the others goes to `faults`.
pub fn read(manifest: &Value, faults: &mut Vec<String>) -> Vec<(String, Combo)> {
    let entries = match manifest.pointer("/contributes/keys") {
        None => return Vec::new(),
        Some(Value::Object(m)) => m,
        Some(_) => {
            faults.push(tr!("plugins.manifest.keysNotObject", field = FIELD));
            return Vec::new();
        }
    };
    if entries.len() > MAX_KEYS {
        faults.push(tr!("plugins.manifest.keyMany", field = FIELD, max = MAX_KEYS));
    }
    let mut out: Vec<(String, Combo)> = Vec::new();
    for (command, key) in entries.iter().take(MAX_KEYS) {
        match key.as_str().and_then(|k| Combo::parse(k).ok()) {
            Some(c) if out.iter().any(|(_, o)| *o == c) => {
                faults.push(tr!("plugins.manifest.twice", field = FIELD, value = c.to_string()))
            }
            Some(c) => out.push((command.clone(), c)),
            None => faults.push(tr!("plugins.manifest.badKey", command = command)),
        }
    }
    out
}
