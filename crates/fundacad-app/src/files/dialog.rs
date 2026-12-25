//! Every file dialog is made here, so that it belongs to a window and cannot hide behind it.

/// Windows disables the owner while the dialog is open, macOS shows it as a sheet on it, a Linux portal keeps it
/// above it. Make it outside any await, the parent is a raw handle.
pub fn file_dialog(window: &gpui::Window) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().set_parent(window)
}

#[cfg(test)]
#[path = "dialog_tests.rs"]
mod tests;
