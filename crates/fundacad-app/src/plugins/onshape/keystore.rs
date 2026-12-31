//! The plugin's keys in the OS credential store (Credential Manager, Keychain, Secret Service), never a file, as
//! FundaCAD 1's keystore.rs kept them, so keys saved there are found here. Without a store the call fails, it never
//! falls back to plain text.

#[cfg(test)]
#[path = "keystore_tests.rs"]
pub(crate) mod tests;

#[cfg(not(target_os = "android"))]
use keyring::{Entry, Error};
#[cfg(target_os = "android")]
use no_store::{Entry, Error};

use super::client::Keys;

const SERVICE: &str = "FundaCAD";
const ACCESS: &str = "access-key";
const SECRET: &str = "secret-key";
const MAX_LEN: usize = 2048;

fn entry(plugin: &str, name: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, &format!("{plugin}/{name}")).map_err(store_error)
}

#[cfg(not(target_os = "android"))]
fn store_error(e: Error) -> String {
    crate::i18n::tr!("onshape.keys.storeError", error = e.to_string())
}

#[cfg(target_os = "android")]
fn store_error(_: Error) -> String {
    crate::i18n::t("onshape.keys.noStore")
}

fn get(e: &Entry) -> Result<Option<String>, String> {
    match e.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(Error::NoEntry) => Ok(None),
        Err(err) => Err(store_error(err)),
    }
}

fn delete(e: &Entry) -> Result<(), String> {
    match e.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(err) => Err(store_error(err)),
    }
}

fn set(e: &Entry, value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_LEN {
        return Err(crate::i18n::t("onshape.keys.length"));
    }
    e.set_password(value).map_err(store_error)
}

pub fn load(plugin: &str) -> Result<Option<Keys>, String> {
    let access = get(&entry(plugin, ACCESS)?)?;
    let secret = get(&entry(plugin, SECRET)?)?;
    Ok(access.zip(secret).map(|(access, secret)| Keys { access, secret }))
}

pub fn save(plugin: &str, keys: &Keys) -> Result<(), String> {
    set(&entry(plugin, ACCESS)?, &keys.access)?;
    set(&entry(plugin, SECRET)?, &keys.secret).inspect_err(|_| {
        let _ = forget(plugin);
    })
}

pub fn forget(plugin: &str) -> Result<(), String> {
    delete(&entry(plugin, ACCESS)?)?;
    delete(&entry(plugin, SECRET)?)
}

/// The keychain's name for key `name` of a package, apart from the Onshape plugin's own.
fn package_entry(plugin: &str, name: &str) -> Result<Entry, String> {
    entry(plugin, &format!("package/{name}"))
}

pub fn read(plugin: &str, name: &str) -> Result<Option<String>, String> {
    get(&package_entry(plugin, name)?)
}

pub fn keep(plugin: &str, name: &str, value: &str) -> Result<(), String> {
    set(&package_entry(plugin, name)?, value)
}

pub fn erase(plugin: &str, name: &str) -> Result<(), String> {
    delete(&package_entry(plugin, name)?)
}

/// Android's key store is not wired in yet, so keys cannot be saved there.
#[cfg(target_os = "android")]
mod no_store {
    pub struct Entry;

    pub enum Error {
        NoEntry,
        Unsupported,
    }

    impl Entry {
        pub fn new(_service: &str, _user: &str) -> Result<Self, Error> {
            Ok(Self)
        }

        pub fn get_password(&self) -> Result<String, Error> {
            Err(Error::NoEntry)
        }

        pub fn set_password(&self, _password: &str) -> Result<(), Error> {
            Err(Error::Unsupported)
        }

        pub fn delete_credential(&self) -> Result<(), Error> {
            Err(Error::NoEntry)
        }
    }
}
