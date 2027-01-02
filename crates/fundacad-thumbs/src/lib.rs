//! The thumbnail handler of the Windows installer. Windows starts it in a process apart from Explorer, as it takes the
//! file as a stream. It gives the picture inside the file or fails, and Explorer then shows the file icon.
#![cfg(windows)]
// The linker wants the two exports marked PRIVATE, which rustc cannot do.
#![allow(unknown_lints, linker_messages)]

mod bitmap;
mod stream;

use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, ERROR_ALREADY_INITIALIZED, E_FAIL, E_POINTER, E_UNEXPECTED,
    S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl, IStream};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::{IThumbnailProvider, IThumbnailProvider_Impl, WTSAT_RGB, WTS_ALPHATYPE};
use windows_core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT};

/// What installer.nsi registers the DLL under.
pub const CLASS: GUID = GUID::from_u128(0x869fb4ad_0ba3_4e43_a261_f22e72aae1bc);

/// The objects and locks that keep the DLL loaded.
static IN_USE: AtomicU32 = AtomicU32::new(0);

struct InUse;

impl InUse {
    fn new() -> Self {
        IN_USE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn guarded(f: impl FnOnce() -> Result<()>) -> Result<()> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_FAIL.into()))
}

#[implement(IThumbnailProvider, IInitializeWithStream, Agile = false)]
struct Handler {
    file: RefCell<Option<IStream>>,
    _in_use: InUse,
}

impl IInitializeWithStream_Impl for Handler_Impl {
    fn Initialize(&self, stream: Ref<'_, IStream>, _mode: u32) -> Result<()> {
        guarded(|| {
            let mut file = self.file.borrow_mut();
            if file.is_some() {
                return Err(ERROR_ALREADY_INITIALIZED.into());
            }
            *file = Some(stream.ok()?.clone());
            Ok(())
        })
    }
}

impl IThumbnailProvider_Impl for Handler_Impl {
    fn GetThumbnail(&self, size: u32, bitmap: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> Result<()> {
        guarded(|| {
            if bitmap.is_null() || alpha.is_null() {
                return Err(E_POINTER.into());
            }
            let file = self.file.borrow().clone().ok_or(E_UNEXPECTED)?;
            let jpeg = fundacad_format::preview::read(&mut stream::Stream(file)).ok_or(E_FAIL)?;
            let made = bitmap::fitted(&jpeg, size)?;
            // SAFETY: both were checked, and the caller owns them for the call.
            unsafe {
                bitmap.write(made);
                alpha.write(WTSAT_RGB);
            }
            Ok(())
        })
    }
}

#[implement(IClassFactory, Agile = false)]
struct Factory {
    _in_use: InUse,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<'_, IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        guarded(|| {
            if iid.is_null() || object.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: both were checked, and query writes null for an interface the handler does not have.
            unsafe {
                object.write(std::ptr::null_mut());
                if !outer.is_null() {
                    return Err(CLASS_E_NOAGGREGATION.into());
                }
                let handler: IUnknown = Handler { file: RefCell::new(None), _in_use: InUse::new() }.into();
                handler.query(iid, object).ok()
            }
        })
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            std::mem::forget(InUse::new());
        } else {
            drop(InUse);
        }
        Ok(())
    }
}

/// # Safety
/// Windows calls it as COM's DllGetClassObject, with pointers that are valid or null.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    let made = guarded(|| {
        if class.is_null() || iid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        object.write(std::ptr::null_mut());
        if *class != CLASS {
            return Err(CLASS_E_CLASSNOTAVAILABLE.into());
        }
        let factory: IUnknown = Factory { _in_use: InUse::new() }.into();
        factory.query(iid, object).ok()
    });
    made.into()
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if IN_USE.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
