//! Shows the first page of a PDF as its picture in the Explorer of Windows.
//!
//! The Explorer loads this library, through COM, in a process of its own, so a PDF that goes wrong
//! closes neither the Explorer nor the apps. The installer writes the keys that Windows needs to
//! find it: see `installer/setup.iss`.

#![cfg(windows)]

mod bitmap;
mod provider;

use std::ffi::c_void;

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, S_FALSE,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows_core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use provider::Provider;

/// What Windows calls this library. The installer has the same code.
pub const CLASS: GUID = GUID::from_u128(0x8f0d5a64_2c1b_4e8e_a3f7_51c9d27be604);

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if object.is_null() || interface.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: COM gives valid pointers, and they are not null.
        unsafe { *object = std::ptr::null_mut() };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let provider: IUnknown = Provider::default().into();
        // SAFETY: as above.
        unsafe { provider.query(interface, object) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        // The library is never unloaded.
        Ok(())
    }
}

/// Gives Windows what makes the thumbnails.
///
/// # Safety
///
/// Only for COM, which gives valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    interface: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if class.is_null() || interface.is_null() || object.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM gives valid pointers, and they are not null.
    unsafe {
        *object = std::ptr::null_mut();
        if *class != CLASS {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(interface, object)
    }
}

/// Tells Windows not to unload the library. Its process ends by itself soon after its work.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
