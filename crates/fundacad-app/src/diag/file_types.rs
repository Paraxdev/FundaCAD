//! FundaCAD 1's uninstaller can leave `.funda` with a class it has just deleted, and a double click then does nothing.
//! An installed copy looks for that once per start and takes the extension back, never from a class that exists.

#[cfg(test)]
#[path = "file_types_tests.rs"]
mod tests;

/// The extensions both apps register, with the classes packaging/fc2/windows/installer.nsi writes for ours.
const TYPES: [(&str, &str); 2] =
    [(".funda", "FundaCAD2Experimental.funda"), (".fundab", "FundaCAD2Experimental.fundab")];

/// `Software\Classes`, behind a trait so no test reaches the real registry.
trait Classes {
    /// A value of an extension's key for this user, `""` for the owner.
    fn user(&self, ext: &str, value: &str) -> Option<String>;
    /// The owner of an extension for the whole PC.
    fn machine(&self, ext: &str) -> Option<String>;
    fn has_class(&self, class: &str) -> bool;
    fn set_owner(&mut self, ext: &str, class: &str) -> Result<(), String>;
}

/// The extensions taken back.
fn repair(classes: &mut impl Classes) -> Vec<&'static str> {
    let mut taken = Vec::new();
    for (ext, ours) in TYPES {
        if !classes.has_class(ours) {
            continue;
        }
        let named = |s: &String| !s.is_empty();
        let owner = classes.user(ext, "").filter(named).or_else(|| classes.machine(ext).filter(named));
        let dead = match owner {
            Some(class) => !classes.has_class(&class),
            // The installer leaves this value when it takes an extension, so somebody else has cleared the owner since.
            None => classes.user(ext, &format!("{ours}_backup")).is_some(),
        };
        if dead {
            match classes.set_owner(ext, ours) {
                Ok(()) => taken.push(ext),
                Err(e) => log::warn!("{ext} files have no app, and they could not be taken back: {e}"),
            }
        }
    }
    taken
}

/// Only a copy the setup installed owns file types, not a portable one, an unpacked folder or a debug build.
fn applies(install: &Result<super::update_install::Target, super::update_install::Manual>, debug: bool) -> bool {
    !debug && matches!(install, Ok(super::update_install::Target::Setup { .. }))
}

#[cfg(not(test))]
pub fn check_in_background() {
    if !applies(&super::update_install::detect(), cfg!(debug_assertions)) {
        return;
    }
    std::thread::spawn(|| {
        let taken = repair(&mut registry::Real);
        if !taken.is_empty() {
            log::info!("{} opened with an app that is gone, now with this one", taken.join(" and "));
            registry::tell_explorer();
        }
    });
}

#[cfg(not(test))]
mod registry {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

    pub struct Real;

    fn path(ext: &str) -> HSTRING {
        HSTRING::from(format!("Software\\Classes\\{ext}"))
    }

    fn read(hive: HKEY, ext: &str, value: &str) -> Option<String> {
        let mut buf = [0u16; 512];
        let mut len = std::mem::size_of_val(&buf) as u32;
        let (key, value) = (path(ext), HSTRING::from(value));
        // SAFETY: `len` is the size of `buf` in bytes, and every pointer outlives the call.
        let got = unsafe {
            RegGetValueW(hive, &key, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
        };
        (got == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    impl super::Classes for Real {
        fn user(&self, ext: &str, value: &str) -> Option<String> {
            read(HKEY_CURRENT_USER, ext, value)
        }

        fn machine(&self, ext: &str) -> Option<String> {
            read(HKEY_LOCAL_MACHINE, ext, "")
        }

        /// Any answer but "not found" counts as there, a class that may not be read included.
        fn has_class(&self, class: &str) -> bool {
            let mut key = HKEY::default();
            // SAFETY: the opened key is closed here and used nowhere else.
            unsafe {
                let got = RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(class), None, KEY_READ, &mut key);
                if got == ERROR_SUCCESS {
                    let _ = RegCloseKey(key);
                }
                got != ERROR_FILE_NOT_FOUND
            }
        }

        fn set_owner(&mut self, ext: &str, class: &str) -> Result<(), String> {
            let text: Vec<u16> = class.encode_utf16().chain([0]).collect();
            let bytes = std::mem::size_of_val(text.as_slice()) as u32;
            let (key, name) = (path(ext), HSTRING::new());
            // SAFETY: `bytes` is the size of `text`, ending in its nul.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(text.as_ptr().cast()), bytes) }
                .ok()
                .map_err(|e| e.message())
        }
    }

    pub fn tell_explorer() {
        // SAFETY: this event takes no items.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    }
}
