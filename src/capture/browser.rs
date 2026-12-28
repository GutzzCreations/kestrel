//! Web pages as sources, for alerts, chat and overlays.
//!
//! The page runs in Edge's engine, which is part of Windows, in processes of its own. It draws
//! into a visual that no window shows, and Windows Graphics Capture hands us that visual's
//! picture with its transparency. All of this is loaded only while a page is in use.

use super::{Source, Status, wgc::Session};
use crate::{
    engine::compositor::{Frame, Mode},
    gpu::Gpu,
};
use parking_lot::Mutex;
use std::{
    sync::{Arc, mpsc::{Receiver, TryRecvError, channel}},
    time::{Duration, Instant},
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NewWindowRequestedEventHandler, PermissionRequestedEventHandler,
    ProcessFailedEventHandler,
};
use windows::{
    Graphics::Capture::GraphicsCaptureItem,
    UI::Composition::Compositor,
    Win32::{
        Foundation::{LPARAM, RECT, WPARAM},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            Threading::GetCurrentThreadId,
            WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
            },
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, HSTRING, Interface, Result, w},
};
use windows_numerics::Vector2;

const RETRY: Duration = Duration::from_secs(5);

/// What the page is and how it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub url: String,
    pub size: (u32, u32),
    pub css: String,
    pub muted: bool,
}

/// Turns what the user typed into an address.
pub fn address(text: &str) -> String {
    let t = text.trim();
    let b = t.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        // A file on this PC. Characters with a meaning in addresses need care.
        let path = t.replace('%', "%25").replace('#', "%23").replace('?', "%3F").replace('\\', "/");
        return format!("file:///{path}");
    }
    let scheme = t.split_once(':').is_some_and(|(s, rest)| {
        rest.starts_with("//") || matches!(s, "about" | "data")
    });
    if scheme || t.is_empty() { t.into() } else { format!("https://{t}") }
}

struct Link {
    thread: u32,
    item: Option<GraphicsCaptureItem>,
    status: Status,
    ended: bool,
}

pub struct BrowserSource {
    gpu: Gpu,
    page: Page,
    fps: f64,
    link: Arc<Mutex<Link>>,
    session: Option<Session>,
    status: Status,
    retry: Option<Instant>,
}

impl BrowserSource {
    pub fn new(gpu: &Gpu, page: Page, fps: f64) -> Self {
        let link = launch(&page);
        Self { gpu: gpu.clone(), page, fps, link, session: None, status: Status::Starting, retry: None }
    }
}

fn launch(page: &Page) -> Arc<Mutex<Link>> {
    let link = Arc::new(Mutex::new(Link { thread: 0, item: None, status: Status::Starting, ended: false }));
    let (l, page) = (link.clone(), page.clone());
    let run = move || {
        unsafe {
            // Gives the thread a message queue before anyone sends to it.
            let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
        }
        l.lock().thread = unsafe { GetCurrentThreadId() };
        let why = match host(&page, &l) {
            Ok(()) => "The page stopped".to_string(),
            Err(e) => e,
        };
        let mut l = l.lock();
        (l.ended, l.item, l.status) = (true, None, Status::Waiting(why));
    };
    std::thread::Builder::new().name("browser".into()).spawn(run).expect("spawn browser thread");
    link
}

fn quit(link: &Mutex<Link>) {
    // A thread that has not set its number yet notices `ended` instead.
    let mut l = link.lock();
    if l.thread != 0 && !l.ended {
        unsafe {
            let _ = PostThreadMessageW(l.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    l.ended = true;
}

impl Drop for BrowserSource {
    fn drop(&mut self) {
        self.session = None;
        quit(&self.link);
    }
}

impl Source for BrowserSource {
    fn poll(&mut self) -> bool {
        let mut changed = false;
        let (item, status, ended) = {
            let mut l = self.link.lock();
            (l.item.take(), l.status.clone(), l.ended)
        };
        if let Some(item) = item {
            match Session::open(&self.gpu, &item, 0, self.fps, false, None) {
                Ok(s) => self.session = Some(s),
                Err(e) => self.status = Status::Waiting(e.message()),
            }
        }
        if ended {
            changed |= self.session.take().is_some();
            self.status = status;
            let at = *self.retry.get_or_insert_with(|| Instant::now() + RETRY);
            if Instant::now() > at {
                self.retry = None;
                self.link = launch(&self.page);
            }
            return changed;
        }
        if let Some(s) = &mut self.session {
            match s.poll(&self.gpu) {
                Ok(new) => {
                    changed |= new;
                    if let Some(f) = s.frame.as_mut() {
                        f.mode = Mode::Premultiplied;
                    }
                }
                Err(e) => {
                    self.session = None;
                    self.status = Status::Waiting(e.message());
                    return true;
                }
            }
            self.status = status;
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

/// Handles messages until `rx` has something. Returns nothing when asked to quit.
unsafe fn wait<T>(rx: &Receiver<T>) -> Option<T> {
    unsafe {
        let mut m = MSG::default();
        loop {
            match rx.try_recv() {
                Ok(v) => return Some(v),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => {}
            }
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                return None;
            }
            DispatchMessageW(&m);
        }
    }
}

/// Runs the page on this thread until told to quit.
fn host(page: &Page, link: &Arc<Mutex<Link>>) -> std::result::Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = show(page, link).map_err(|e| e.message());
        CoUninitialize();
        result.and_then(|r| r)
    }
}

unsafe fn show(page: &Page, link: &Arc<Mutex<Link>>) -> Result<std::result::Result<(), String>> {
    unsafe {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let _queue = CreateDispatcherQueueController(options)?;
        let none = WINDOW_EX_STYLE(0);
        let window = CreateWindowExW(none, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;

        let (tx, rx) = channel();
        let options = CoreWebView2EnvironmentOptions::default();
        // Alerts have to play their sounds without a click.
        options.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required".into());
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let folder = if cfg!(test) { std::env::temp_dir().join("kestrel-test-browser") } else { crate::store::data_dir().join("Browser") };
        let folder = HSTRING::from(folder.as_path());
        let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
            let _ = tx.send(result.map(|_| env));
            Ok(())
        }));
        if let Err(e) = CreateCoreWebView2EnvironmentWithOptions(None, &folder, &options, &done) {
            let missing = e.code().0 as u32 == 0x8007_0002;
            return if missing { Ok(Err("Needs Microsoft Edge WebView2, which this PC does not have".into())) } else { Err(e) };
        }
        let Some(env) = wait(&rx) else { return Ok(Ok(())) };
        let env: ICoreWebView2Environment3 = env?.unwrap().cast()?;

        let (tx, rx) = channel();
        let done = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |result, c| {
            let _ = tx.send(result.map(|_| c));
            Ok(())
        }));
        env.CreateCoreWebView2CompositionController(window, &done)?;
        let Some(host) = wait(&rx) else { return Ok(Ok(())) };
        let host = host?.unwrap();
        let control: ICoreWebView2Controller3 = host.cast()?;

        let (width, height) = page.size;
        let root = Compositor::new()?.CreateContainerVisual()?;
        root.SetSize(Vector2 { X: width as f32, Y: height as f32 })?;
        root.SetIsVisible(true)?;
        host.SetRootVisualTarget(&root)?;
        // One page pixel is one canvas pixel, whatever the scaling of the display.
        control.SetShouldDetectMonitorScaleChanges(false)?;
        control.SetRasterizationScale(1.0)?;
        control.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS)?;
        control.SetBounds(RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 })?;
        control.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
        control.SetIsVisible(true)?;

        let view = control.CoreWebView2()?;
        let s = view.Settings()?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetAreDefaultScriptDialogsEnabled(false)?;
        s.SetAreHostObjectsAllowed(false)?;
        s.SetIsWebMessageEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        if page.muted
            && let Ok(v) = view.cast::<ICoreWebView2_8>()
        {
            v.SetIsMuted(true)?;
        }
        let css = serde_json::to_string(&page.css).unwrap_or_default();
        if !page.css.trim().is_empty() {
            // Early, so nothing flashes, and again at the end, so it wins over the page's own.
            let script = format!(
                "if(window===window.top){{const s=document.createElement('style');s.textContent={css};\
                 const add=()=>(document.head||document.documentElement)?.appendChild(s);add();\
                 addEventListener('DOMContentLoaded',add)}}"
            );
            view.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), None)?;
        }

        // Nobody can answer questions or see other windows here.
        let mut token = 0;
        let no_windows = NewWindowRequestedEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetHandled(true))));
        view.add_NewWindowRequested(&no_windows, &mut token)?;
        let deny = PermissionRequestedEventHandler::create(Box::new(|_, a| {
            a.map_or(Ok(()), |a| a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY))
        }));
        view.add_PermissionRequested(&deny, &mut token)?;
        let crashed = ProcessFailedEventHandler::create(Box::new(|_, a| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(a) = a {
                a.ProcessFailedKind(&mut kind)?;
            }
            // Helper processes come back by themselves.
            if matches!(
                kind,
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                    | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
            ) {
                PostQuitMessage(0);
            }
            Ok(())
        }));
        view.add_ProcessFailed(&crashed, &mut token)?;
        let url = HSTRING::from(address(&page.url));
        let l = link.clone();
        let loaded = NavigationCompletedEventHandler::create(Box::new(move |view, a| {
            let (mut ok, mut code) = (BOOL(0), COREWEBVIEW2_WEB_ERROR_STATUS::default());
            if let Some(a) = a {
                a.IsSuccess(&mut ok)?;
                a.WebErrorStatus(&mut code)?;
            }
            // A page with an error number, such as 404, still arrived. Its text helps more than ours.
            let arrived = ok.as_bool() || code == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
            if arrived {
                let mut l = l.lock();
                if l.status == Status::Starting {
                    l.status = Status::Live;
                }
            } else if code != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                // Viewers should see nothing, not Edge's error page.
                l.lock().status = Status::Waiting("The page did not load. Trying again.".into());
                if let Some(v) = view {
                    v.Navigate(w!("about:blank"))?;
                }
                SetTimer(None, 0, RETRY.as_millis() as u32, None);
            }
            Ok(())
        }));
        view.add_NavigationCompleted(&loaded, &mut token)?;

        let item = GraphicsCaptureItem::CreateFromVisual(&root)?;
        {
            let mut l = link.lock();
            if l.ended {
                let _ = control.Close();
                return Ok(Ok(()));
            }
            l.item = Some(item);
        }
        view.Navigate(&url)?;

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_TIMER && m.hwnd.is_invalid() {
                let _ = KillTimer(None, m.wParam.0);
                link.lock().status = Status::Starting;
                view.Navigate(&url)?;
                continue;
            }
            DispatchMessageW(&m);
        }
        let _ = control.Close();
        let _ = DestroyWindow(window);
        // Lets the engine say goodbye properly.
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
        Ok(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed() {
        for (typed, wanted) in [
            (" example.com/chat ", "https://example.com/chat"),
            ("http://localhost:8080", "http://localhost:8080"),
            ("localhost:8080", "https://localhost:8080"),
            (r"C:\My overlays\100% #1.html", "file:///C:/My overlays/100%25 %231.html"),
            ("about:blank", "about:blank"),
            ("", ""),
        ] {
            assert_eq!(address(typed), wanted);
        }
    }

    /// Shows a half transparent page and looks at its pixels.
    #[test]
    fn a_page_keeps_its_transparency() {
        let dir = std::env::temp_dir().join(format!("kestrel-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("overlay #1.html");
        let html = "<body style='background:white'><div style='position:fixed;left:0;top:0;width:100px;height:100px;\
                    background:rgba(255,0,0,.5)'></div><div id=moves style='position:fixed;left:200px;top:0;width:50px;\
                    height:50px;background:rgb(0,255,0)'></div><script>let n=0;setInterval(()=>{moves.style.top=(n++%50)+'px'},\
                    16)</script>";
        std::fs::write(&file, html).unwrap();
        let gpu = Gpu::new().unwrap();
        let css = "body { background: transparent !important; }".to_string();
        let page = Page { url: file.display().to_string(), size: (320, 240), css, muted: true };
        let mut s = BrowserSource::new(&gpu, page, 60.0);
        let (begun, mut frames, mut seen) = (Instant::now(), 0, None);
        while begun.elapsed() < Duration::from_secs(20) && (frames < 30 || seen.is_none()) {
            if s.poll()
                && let Some(f) = s.frame()
            {
                frames += 1;
                let texture: windows::Win32::Graphics::Direct3D11::ID3D11Texture2D =
                    unsafe { f.planes[0].as_ref().unwrap().GetResource().unwrap().cast().unwrap() };
                let px = gpu.read_back(&texture).unwrap();
                let at = |x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * 320 + x) * 4..][..4]).unwrap();
                let (red, empty) = (at(50, 50), at(150, 150));
                if empty == [0; 4] && red[3].abs_diff(128) < 3 && red[2].abs_diff(128) < 3 && red[0] < 3 {
                    assert_eq!(f.size, (320.0, 240.0));
                    seen = Some(red);
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        println!("{frames} frames in {:?}, {seen:?}, {:?}", begun.elapsed(), s.status());
        assert!(seen.is_some() && frames >= 30);
        assert_eq!(s.status(), Status::Live);
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
