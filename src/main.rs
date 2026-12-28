#![windows_subsystem = "windows"]

use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow},
    },
    core::w,
};

fn main() {
    let dir = kestrel::store::data_dir();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("crash.log"), format!("Kestrel {}\n{info}\n", env!("CARGO_PKG_VERSION")));
    }));
    // A second copy would fight over hotkeys and settings, so bring the first one forward instead.
    let restarted = std::env::args().any(|a| a == "--restarted");
    let separate = std::env::var_os("KESTREL_DATA").is_some();
    unsafe {
        let _instance = CreateMutexW(None, false, w!("Local\\KestrelRecorder"));
        if GetLastError() == ERROR_ALREADY_EXISTS && !restarted && !separate {
            if let Ok(window) = FindWindowW(None, w!("Kestrel")) {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            }
            return;
        }
    }
    if let Err(e) = kestrel::ui::app::run() {
        kestrel::report(&format!("Kestrel could not start: {e}"));
    }
}
