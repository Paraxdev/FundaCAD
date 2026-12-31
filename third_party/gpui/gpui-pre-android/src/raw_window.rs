// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! The activity's `ANativeWindow` as wgpu wants it.

use std::fmt;

use ndk::native_window::NativeWindow;
use raw_window_handle as rwh;

/// An `ANativeWindow` as wgpu wants it: cloneable, thread-safe, with a display handle.
#[derive(Clone)]
pub(crate) struct RawWindow(pub(crate) NativeWindow);

impl fmt::Debug for RawWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("RawWindow").field(&self.0.ptr()).finish()
    }
}

impl rwh::HasWindowHandle for RawWindow {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        rwh::HasWindowHandle::window_handle(&self.0)
    }
}

impl rwh::HasDisplayHandle for RawWindow {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Ok(rwh::DisplayHandle::android())
    }
}
