//! Finding windows, screens and webcams.

use windows::{
    Win32::{
        Foundation::*,
        Devices::Display::*,
        Graphics::{
            Dwm::*,
            Dxgi::{Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, IDXGIFactory1, IDXGIOutput6},
            Gdi::*,
        },
        System::Threading::*,
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Interface, PWSTR},
};

#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub handle: isize,
    pub title: String,
    pub exe: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfo {
    pub handle: isize,
    /// Such as `\\.\DISPLAY1`.
    pub device: String,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

pub fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Executable file name of the process that owns a window, such as `game.exe`.
pub fn exe_name(hwnd: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if ok.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("").to_string()
    }
}

fn is_own(hwnd: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// Hidden by the system, such as suspended store apps and windows on other virtual desktops.
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
    }
    cloaked != 0
}

/// Windows a person would recognize as open apps.
pub fn windows() -> Vec<WindowInfo> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<WindowInfo>) };
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        let shown = unsafe { IsWindowVisible(hwnd) }.as_bool() && ex & WS_EX_TOOLWINDOW.0 == 0;
        if shown && !is_cloaked(hwnd) && !is_own(hwnd) {
            let title = title(hwnd);
            if !title.is_empty() && title != "Program Manager" {
                out.push(WindowInfo { handle: hwnd.0 as isize, title, exe: exe_name(hwnd) });
            }
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

pub fn screens() -> Vec<ScreenInfo> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<ScreenInfo>) };
        if let Some((info, device)) = monitor_info(m) {
            let r = info.rcMonitor;
            out.push(ScreenInfo {
                handle: m.0 as isize,
                device,
                width: r.right - r.left,
                height: r.bottom - r.top,
                primary: info.dwFlags & 1 != 0,
            });
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out.sort_by_key(|s: &ScreenInfo| (!s.primary, s.device.clone()));
    out
}

fn monitor_info(m: HMONITOR) -> Option<(MONITORINFO, String)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO) }.ok().ok()?;
    let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
    Some((info.monitorInfo, String::from_utf16_lossy(&info.szDevice[..end])))
}

/// How bright the screen shows ordinary white, in nits, if it is in HDR mode.
pub fn hdr_white(factory: &IDXGIFactory1, monitor: HMONITOR) -> Option<f32> {
    unsafe {
        let adapters = (0..).map_while(|i| factory.EnumAdapters1(i).ok());
        let mut screens = adapters.flat_map(|a| (0..).map_while(move |i| a.EnumOutputs(i).ok()));
        let desc = screens.find_map(|o| {
            let d = o.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok()?;
            (d.Monitor == monitor).then_some(d)
        })?;
        (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020).then(|| {
            // What the slider in Windows' settings says. 240 is where it starts out.
            sdr_white(&desc.DeviceName).unwrap_or(240.0)
        })
    }
}

unsafe fn sdr_white(device: &[u16; 32]) -> Option<f32> {
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).ok().ok()?;
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let all = QDC_ONLY_ACTIVE_PATHS;
        QueryDisplayConfig(all, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), None).ok().ok()?;
        path.iter().take(paths as usize).find_map(|p| {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            name.header.size = size_of_val(&name) as u32;
            (name.header.adapterId, name.header.id) = (p.sourceInfo.adapterId, p.sourceInfo.id);
            if DisplayConfigGetDeviceInfo(&mut name.header) != 0 || name.viewGdiDeviceName != *device {
                return None;
            }
            let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
            white.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
            white.header.size = size_of_val(&white) as u32;
            (white.header.adapterId, white.header.id) = (p.targetInfo.adapterId, p.targetInfo.id);
            // Thousandths of 80 nits.
            (DisplayConfigGetDeviceInfo(&mut white.header) == 0).then(|| white.SDRWhiteLevel as f32 * 0.08)
        })
    }
}

/// The active window, if it covers its whole screen the way a game does.
pub fn fullscreen_window() -> Option<HWND> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || is_own(hwnd) || is_cloaked(hwnd) {
            return None;
        }
        // A maximized window keeps its caption; a fullscreen one does not.
        if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "ForegroundStaging"]
            .contains(&class.as_str())
        {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        let m = monitor_info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?.0.rcMonitor;
        (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom).then_some(hwnd)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_primary_screen() {
        let s = super::screens();
        assert!(s[0].primary && s[0].width > 0 && s[0].device.starts_with(r"\\.\DISPLAY"));
        super::windows();
    }
}
