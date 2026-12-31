use std::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use keyring::credential::{Credential, CredentialApi, CredentialBuilderApi};

use super::*;

type Kept = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

struct Slot(Kept, String);

impl CredentialApi for Slot {
    fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
        self.0.lock().unwrap().insert(self.1.clone(), secret.to_vec());
        Ok(())
    }
    fn get_secret(&self) -> keyring::Result<Vec<u8>> {
        self.0.lock().unwrap().get(&self.1).cloned().ok_or(keyring::Error::NoEntry)
    }
    fn delete_credential(&self) -> keyring::Result<()> {
        self.0.lock().unwrap().remove(&self.1).map(drop).ok_or(keyring::Error::NoEntry)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn debug_fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

struct Slots(Kept);

impl CredentialBuilderApi for Slots {
    fn build(&self, _: Option<&str>, service: &str, user: &str) -> keyring::Result<Box<Credential>> {
        Ok(Box::new(Slot(self.0.clone(), format!("{service}/{user}"))))
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A keychain in memory for the whole test run, since the crate's own mock keeps a value per Entry, not per name.
pub(crate) fn in_memory() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| keyring::set_default_credential_builder(Box::new(Slots(Kept::default()))));
}

#[test]
fn a_secret_round_trips_and_a_missing_one_is_none() {
    in_memory();
    let e = entry("FundaCAD.Onshape", SECRET).unwrap();
    assert_eq!(get(&e).unwrap(), None);
    set(&e, "not-a-real-secret").unwrap();
    assert_eq!(get(&e).unwrap().as_deref(), Some("not-a-real-secret"));
    delete(&e).unwrap();
    assert_eq!(get(&e).unwrap(), None);
    delete(&e).unwrap();
    assert!(set(&e, "").is_err());
    assert!(set(&e, &"x".repeat(MAX_LEN + 1)).is_err());
}
