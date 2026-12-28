//! Screen, window and game capture through Windows Graphics Capture.
//!
//! Frames stay on the GPU. Nothing is injected into the captured app.

use super::{Source, Status, list};
use crate::{
    engine::compositor::{Frame, Mode},
    gpu::Gpu,
    model::SourceKind,
};
use std::time::{Duration, Instant};
use windows::{
    Foundation::TimeSpan,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HWND,
        Graphics::{Direct3D11::*, Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1}, Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow}},
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::WindowsAndMessaging::{IsWindow},
    },
    core::{Interface, Result, factory},
};

/// One frame on display plus two for the system to fill.
const BUFFERS: i32 = 3;
const RETRY: Duration = Duration::from_millis(500);

pub struct WgcSource {
    gpu: Gpu,
    kind: SourceKind,
    fps: f64,
    session: Option<Session>,
    next_check: Instant,
    status: Status,
}

pub(super) struct Session {
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// Window handle, or 0 for a screen.
    hwnd: isize,
    size: SizeInt32,
    /// Keeps the texture behind `frame` from being reused by the system.
    held: Option<Direct3D11CaptureFrame>,
    pub frame: Option<Frame>,
    /// The pool cycles through a few textures, so their views are worth keeping.
    views: Vec<(usize, ID3D11ShaderResourceView)>,
    format: DirectXPixelFormat,
    screen: Option<ScreenState>,
}

/// The screen a capture is on, and whether that is in HDR mode.
pub(super) struct ScreenState {
    monitor: HMONITOR,
    factory: IDXGIFactory1,
    /// Brightness of ordinary white in nits, in HDR mode.
    white: Option<f32>,
}

impl ScreenState {
    fn of(monitor: HMONITOR) -> Option<Self> {
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
        let white = list::hdr_white(&factory, monitor);
        Some(Self { monitor, factory, white })
    }

    /// Looks whether the window moved to another screen or HDR was switched. Costs next to
    /// nothing while neither happened.
    fn changed(&mut self, hwnd: isize) -> bool {
        let now = if hwnd == 0 { self.monitor } else { monitor_of(hwnd) };
        if now == self.monitor && unsafe { self.factory.IsCurrent() }.as_bool() {
            return false;
        }
        let Some(new) = Self::of(now) else { return false };
        let changed = new.white != self.white;
        *self = new;
        changed
    }
}

fn monitor_of(hwnd: isize) -> HMONITOR {
    unsafe { MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST) }
}

impl WgcSource {
    pub fn new(gpu: &Gpu, kind: SourceKind, fps: f64) -> Self {
        Self {
            gpu: gpu.clone(),
            kind,
            fps,
            session: None,
            next_check: Instant::now(),
            status: Status::Starting,
        }
    }

    /// Connects, reconnects or switches target. Runs twice a second.
    fn check_target(&mut self) -> bool {
        let mut current = self.session.as_ref().map(|s| s.hwnd);
        let had_session = current.is_some();
        let moved = |s: &mut Session| s.screen.as_mut().is_some_and(|d| d.changed(s.hwnd));
        if self.session.as_mut().is_some_and(moved) {
            (current, self.session) = (None, None);
        }
        let alive = match current {
            Some(0) => true,
            Some(h) => unsafe { IsWindow(Some(HWND(h as _))) }.as_bool(),
            None => false,
        };
        if had_session && !alive {
            self.session = None;
        }
        let target = match &self.kind {
            SourceKind::Game => match list::fullscreen_window() {
                Some(h) if Some(h.0 as isize) != current => Ok(h.0 as isize),
                _ if alive => return false,
                _ => Err("Waiting for a fullscreen game"),
            },
            _ if alive => return false,
            SourceKind::Window { title, exe } => {
                let all = list::windows();
                all.iter()
                    .find(|w| w.exe == *exe && w.title == *title)
                    .or_else(|| all.iter().find(|w| w.exe == *exe))
                    .map(|w| w.handle)
                    .ok_or("Window is not open")
            }
            _ => Ok(0),
        };
        let result = match target {
            Ok(0) => self.screen().and_then(|m| self.start(0, m)),
            Ok(h) => self.start(h, 0),
            Err(why) => {
                self.status = Status::Waiting(why.into());
                return had_session && !alive;
            }
        };
        match result {
            Ok(s) => {
                self.session = Some(s);
                self.status = Status::Starting;
            }
            Err(e) => self.status = Status::Waiting(e.message()),
        }
        true
    }

    fn screen(&self) -> Result<isize> {
        let SourceKind::Screen { device, .. } = &self.kind else { unreachable!() };
        let all = list::screens();
        all.iter()
            .find(|s| s.device == *device)
            .or(all.first())
            .map(|s| s.handle)
            .ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "No screen found"))
    }

    fn start(&self, hwnd: isize, monitor: isize) -> Result<Session> {
        unsafe {
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = if hwnd != 0 {
                interop.CreateForWindow(HWND(hwnd as _))?
            } else {
                interop.CreateForMonitor(HMONITOR(monitor as _))?
            };
            // These options exist only on newer Windows builds, and capture works without them.
            let cursor = !matches!(self.kind, SourceKind::Screen { cursor: false, .. });
            let screen = ScreenState::of(if hwnd != 0 { monitor_of(hwnd) } else { HMONITOR(monitor as _) });
            Session::open(&self.gpu, &item, hwnd, self.fps, cursor, screen)
        }
    }
}

impl Session {
    pub fn open(
        gpu: &Gpu,
        item: &GraphicsCaptureItem,
        hwnd: isize,
        fps: f64,
        cursor: bool,
        screen: Option<ScreenState>,
    ) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice = gpu.device.cast()?;
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let size = item.Size()?;
            let hdr = screen.as_ref().is_some_and(|s| s.white.is_some());
            let format =
                if hdr { DirectXPixelFormat::R16G16B16A16Float } else { DirectXPixelFormat::B8G8R8A8UIntNormalized };
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &device,
                format,
                BUFFERS,
                size,
            )?;
            let session = pool.CreateCaptureSession(item)?;
            let _ = session.SetIsCursorCaptureEnabled(cursor);
            let _ = session.SetIsBorderRequired(false);
            // Twice the output rate: always a recent frame, without copying at a 165 Hz display's pace.
            let _ = session.SetMinUpdateInterval(TimeSpan { Duration: (5_000_000.0 / fps) as i64 });
            session.StartCapture()?;
            Ok(Session { device, pool, session, hwnd, size, held: None, frame: None, views: Vec::new(), format, screen })
        }
    }

    pub fn poll(&mut self, gpu: &Gpu) -> Result<bool> {
        let mut newest = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            if let Some(old) = newest.replace(f) {
                let _ = old.Close();
            }
        }
        let Some(frame) = newest else { return Ok(false) };
        let size = frame.ContentSize()?;
        if size != self.size && size.Width > 0 && size.Height > 0 {
            // The window was resized. Ask for matching buffers and keep showing the last frame.
            self.size = size;
            let _ = frame.Close();
            self.views.clear();
            self.pool.Recreate(&self.device, self.format, BUFFERS, size)?;
            return Ok(false);
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let tex: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let key = tex.as_raw() as usize;
        let view = match self.views.iter().find(|v| v.0 == key) {
            Some(v) => v.1.clone(),
            None => {
                let v = gpu.srv(&tex, None)?;
                self.views.truncate(8);
                self.views.push((key, v.clone()));
                v
            }
        };
        let size = (size.Width as f32, size.Height as f32);
        let white = self.screen.as_ref().and_then(|s| s.white);
        let mode = if white.is_some() { Mode::Linear } else { Mode::Opaque };
        let color = [white.unwrap_or(0.0), 0.0, 0.0, 0.0];
        self.frame = Some(Frame { planes: [Some(view), None], mode, size, texture_size: size, color });
        if let Some(old) = self.held.replace(frame) {
            let _ = old.Close();
        }
        Ok(true)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.session.Close();
        if let Some(f) = self.held.take() {
            let _ = f.Close();
        }
        let _ = self.pool.Close();
    }
}

impl Source for WgcSource {
    fn poll(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        if now >= self.next_check {
            self.next_check = now + RETRY;
            changed = self.check_target();
        }
        if let Some(s) = &mut self.session {
            match s.poll(&self.gpu) {
                Ok(true) => {
                    self.status = Status::Live;
                    changed = true;
                }
                Ok(false) => {}
                Err(e) => {
                    self.status = Status::Waiting(e.message());
                    self.session = None;
                    changed = true;
                }
            }
        }
        changed
    }

    fn frame(&self) -> Option<&Frame> {
        self.session.as_ref()?.frame.as_ref()
    }

    fn status(&self) -> Status {
        self.status.clone()
    }
}

/// Name of the fullscreen game, to file recordings under. Other windows are left out on purpose:
/// their titles are often private, like a document or a chat.
pub fn current_app_name() -> Option<String> {
    let hwnd = list::fullscreen_window()?;
    let exe = list::exe_name(hwnd);
    let stem = exe.strip_suffix(".exe").or(exe.strip_suffix(".EXE")).unwrap_or(&exe);
    let title = list::title(hwnd);
    // Titles read better than file names, but long ones are usually documents or web pages.
    match (title.trim(), stem) {
        (_, "explorer" | "kestrel" | "") => None,
        (t, _) if (1..=40).contains(&t.chars().count()) => Some(t.to_string()),
        (_, s) => Some(s.to_string()),
    }
}
