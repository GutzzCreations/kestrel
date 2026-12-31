//! Kestrel: a lightweight native screen recorder for Windows.

pub mod audio;
pub mod capture;
pub mod encode;
pub mod engine;
pub mod gpu;
pub mod history;
pub mod hotkeys;
pub mod icon;
pub mod lang;
pub mod model;
pub mod mux;
pub mod output;
pub mod store;
pub mod stream;
pub mod system;
pub mod ui;
pub mod update;
pub mod usage;

/// Shows an error when there is no window to show it in.
pub fn report(text: &str) {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        core::{HSTRING, w},
    };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Kestrel"), MB_OK | MB_ICONERROR);
    }
}
