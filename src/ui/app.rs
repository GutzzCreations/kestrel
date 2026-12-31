//! The window, the event loop, and the state the pages share.

use crate::lang::t;
use super::{
    aero,
    art::{self, Hue, Icon},
    editor::{self, Editor},
    glyphs::Glyph,
    motion,
    panels::{self, Rename},
    preview::{self, Drag},
    render::{Level, Renderer},
    settings::{self, Section},
    settings_keys::Capture,
    skin::{self, Pane},
    theme::{self, Palette, Skin, mix},
    themes_page,
    widgets::{self, Kind, bold, bytes, icon, icon_button, icons, regular},
};
use crate::{
    capture::{Status, list},
    engine::{Command, Engine, Event, Shared, Stats},
    gpu::Gpu,
    history::History,
    hotkeys::{self, Action, Listener},
    model::{
        Corner, DockSize, Typeface, CHANNEL_NAMES, CHANNELS, ColorPreset, Decay, Direction, Hotkeys, Item, Layout, Priority, Project, Scene, Service, Settings, Signals,
        SourceKind, Transform, TransitionKind, Updates,
    },
    store, system,
    usage::{Meter, Usage},
};
use egui::{
    Align2, Color32, FontData, FontDefinitions, FontFamily, Id, Key, Order, Rect, Sense,
    TextStyle, Ui, Vec2, ViewportId, WidgetInfo, Role, pos2, vec2,
};
use parking_lot::Mutex;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::{
            Dwm::*,
            Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
        },
        Graphics::Dxgi::IDXGIDevice3,
        System::Threading::{
            SetProcessWorkingSetSize,
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, HIGH_PRIORITY_CLASS,
            IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, SetPriorityClass,
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetWindowPlacement, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetWindowDisplayAffinity,
                SetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
                WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
            },
        },
    },
    core::{HSTRING, Interface, w},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Icon as WindowIcon, Window, WindowId, WindowLevel},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Studio,
    Themes,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Good,
    Info,
    Bad,
}

struct Toast {
    id: u64,
    tone: Tone,
    text: String,
    file: Option<PathBuf>,
    until: Instant,
}

/// What the engine was last told.
pub struct Sent {
    pub project: Project,
    pub settings: Settings,
    program: Scene,
    staged: Option<Scene>,
    keep: Vec<SourceKind>,
}

impl Sent {
    pub fn new(project: &Project, settings: &Settings) -> Self {
        let program = project.scene().clone();
        Self { project: project.clone(), settings: settings.clone(), program, staged: None, keep: Vec::new() }
    }
}

/// Everything the pages read and change.
pub struct Studio {
    pub project: Project,
    pub settings: Settings,
    pub history: History,
    pub selected: Option<u64>,
    pub page: Page,
    pub section: Section,
    /// What the themes page shows.
    pub tab: themes_page::Tab,
    pub editor: Option<Editor>,
    pub rename: Option<Rename>,
    pub drag: Option<Drag>,
    pub stats: Stats,
    pub items: HashMap<u64, (Option<(f32, f32)>, Status)>,
    pub commands: Vec<Command>,
    /// The scene viewers see, in studio mode. A copy, so changes stay private until it is taken.
    pub on_air: Option<Scene>,
    /// The next change of the scene on the air is a transition, even if it is the same one.
    taking: bool,
    pub palette: Palette,
    /// What the next key press is for, while a hotkey is being set.
    pub capturing: Option<Capture>,
    /// Combinations another app already has.
    pub refused: Arc<Mutex<BTreeSet<String>>>,
    /// Text in the search field of the settings page.
    pub search: String,
    pub fine_tuning: bool,
    /// The readable key of a service, while the streaming page is open.
    pub stream_key: Option<(Service, String)>,
    pub show_key: bool,
    /// Filters of the hotkey list.
    pub key_search: String,
    pub key_filter: Option<String>,
    meter: Meter,
    usage: (Usage, Instant),
    #[allow(clippy::type_complexity)]
    pub devices: Option<(Vec<(String, String)>, Vec<(String, String)>)>,
    pub picked_folder: Arc<Mutex<Option<PathBuf>>>,
    pub shared: Arc<Shared>,
    /// Asks the event loop for a new frame, from any thread.
    pub waker: Arc<dyn Fn() + Send + Sync>,
    /// When a recording begins that is being counted down.
    pub countdown: Option<Instant>,
    toasts: Vec<Toast>,
    next_toast: u64,
    pub(super) confirm_quit: bool,
    pub(super) confirm_stop: bool,
    pub(super) confirm_live: bool,
    quit: bool,
}

impl Studio {
    pub fn new(
        project: Project,
        settings: Settings,
        shared: Arc<Shared>,
        refused: Arc<Mutex<BTreeSet<String>>>,
        waker: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            palette: theme::dressed(&settings.ui),
            project,
            settings,
            history: History::default(),
            selected: None,
            page: Page::Studio,
            section: Section::Video,
            tab: Default::default(),
            editor: None,
            rename: None,
            drag: None,
            stats: Stats::default(),
            items: HashMap::new(),
            commands: Vec::new(),
            on_air: None,
            taking: false,
            capturing: None,
            refused,
            search: String::new(),
            fine_tuning: false,
            stream_key: None,
            show_key: false,
            key_search: String::new(),
            key_filter: None,
            meter: Meter::default(),
            usage: (Usage::default(), Instant::now()),
            devices: None,
            picked_folder: Default::default(),
            shared,
            waker,
            countdown: None,
            toasts: Vec::new(),
            next_toast: 0,
            confirm_quit: false,
            confirm_stop: false,
            confirm_live: false,
            quit: false,
        }
    }

    /// Tells the engine what changed. Returns whether settings and project did.
    pub fn sync(&mut self, sent: &mut Sent, mut send: impl FnMut(Command)) -> bool {
        let (w, h) = self.settings.video.canvas_size();
        let moved = self.project.canvas != (w, h);
        self.project.set_canvas(w, h);
        match (self.settings.ui.studio_mode, &self.on_air) {
            (true, None) => self.on_air = Some(self.project.scene().clone()),
            (true, Some(air)) if moved => {
                // Positions refer to the new canvas from now on.
                let same = self.project.scenes.iter().find(|s| s.id == air.id);
                self.on_air = Some(same.unwrap_or(self.project.scene()).clone());
            }
            (false, Some(air)) => {
                // What viewers see stays on, along with changes made to it meanwhile.
                if self.project.scenes.iter().any(|s| s.id == air.id) && self.project.active != air.id {
                    self.project.active = air.id;
                    self.selected = None;
                }
                self.on_air = None;
            }
            _ => {}
        }
        let (new_settings, new_project) = (self.settings != sent.settings, self.project != sent.project);
        // Settings first: the scene's positions refer to the canvas size they carry.
        if new_settings {
            sent.settings = self.settings.clone();
            send(Command::Settings(Box::new(self.settings.clone())));
        }
        if new_project {
            sent.project = self.project.clone();
        }
        let program = self.on_air.as_ref().unwrap_or(self.project.scene());
        let take = std::mem::take(&mut self.taking) || program.id != sent.program.id;
        if *program != sent.program {
            sent.program = program.clone();
            send(if take { Command::Take(program.clone()) } else { Command::Scene(program.clone()) });
        }
        let staged = self.on_air.is_some().then(|| self.project.scene());
        if staged != sent.staged.as_ref() {
            sent.staged = staged.cloned();
            send(Command::Stage(sent.staged.clone()));
        }
        if new_project || sent.keep.is_empty() {
            let all = self.project.scenes.iter().flat_map(|s| &s.items).map(|i| &i.kind);
            let keep: Vec<_> = all.filter(|k| matches!(k, SourceKind::Browser { keep: true, .. })).cloned().collect();
            if keep != sent.keep {
                sent.keep = keep.clone();
                send(Command::Keep(keep));
            }
        }
        for c in self.commands.drain(..) {
            send(c);
        }
        new_settings || new_project
    }

    /// Starts recording, after a countdown if one is set. A second call stops the countdown.
    pub fn start_recording(&mut self) {
        let seconds = self.settings.ui.countdown;
        if self.countdown.take().is_some() {
            return;
        }
        if seconds == 0 {
            self.commands.push(Command::StartRecording);
        } else {
            self.countdown = Some(Instant::now() + Duration::from_secs(seconds as u64));
        }
    }

    /// Begins the recording once the countdown is over.
    pub fn tick(&mut self) {
        if self.countdown.is_some_and(|at| at <= Instant::now()) {
            self.countdown = None;
            self.commands.push(Command::StartRecording);
        }
    }

    /// A notice nobody has to act on. Left out when only problems should show.
    fn mention(&mut self, tone: Tone, text: impl Into<String>, file: Option<PathBuf>) {
        if !self.settings.ui.quiet {
            self.toast(tone, text, file);
        }
    }

    fn sound(&self, tone: system::Tone) {
        if self.settings.ui.sounds {
            system::play(tone);
        }
    }

    /// Puts the prepared scene on the air.
    pub fn take(&mut self) {
        let Some(old) = self.on_air.take() else { return };
        self.on_air = Some(self.project.scene().clone());
        self.taking = true;
        let other = old.id != self.project.active && self.project.scenes.iter().any(|s| s.id == old.id);
        if self.settings.transition.swap && other {
            self.project.active = old.id;
            self.selected = None;
            self.drag = None;
        }
    }

    /// Changes the project as one undo step.
    pub fn edit(&mut self, change: impl FnOnce(&mut Project)) {
        let before = self.project.clone();
        change(&mut self.project);
        if self.project != before {
            self.history.push(before);
        }
    }

    pub fn source_size(&self, id: u64) -> Option<(f32, f32)> {
        let item = self.project.scene().items.iter().find(|i| i.id == id)?;
        match item.kind {
            SourceKind::Color { .. } => Some((self.project.canvas.0 as f32, self.project.canvas.1 as f32)),
            _ => self.items.get(&id).and_then(|i| i.0),
        }
    }

    /// Where an item sits on the canvas right now.
    pub fn placement(&self, item: &Item) -> Transform {
        let canvas = (self.project.canvas.0 as f32, self.project.canvas.1 as f32);
        item.placement(self.source_size(item.id).unwrap_or(canvas), canvas)
    }

    /// Changes an item's placement, turning automatic layouts into fixed ones.
    pub fn adjust(&mut self, id: u64, change: impl FnOnce(&mut Transform)) {
        let Some(item) = self.project.scene().items.iter().find(|i| i.id == id) else { return };
        let mut t = self.placement(item);
        let is_text = matches!(item.kind, SourceKind::Text { .. });
        change(&mut t);
        if is_text {
            // Text is always drawn at its natural size.
            (t.w, t.h) = (0.0, 0.0);
        }
        self.edit(|p| {
            if let Some(i) = p.item_mut(id) {
                i.layout = Layout::Free;
                i.transform = t;
            }
        });
    }

    pub fn remove_item(&mut self, id: u64) {
        self.edit(|p| p.scene_mut().items.retain(|i| i.id != id));
        self.selected = None;
    }

    pub fn duplicate_item(&mut self, id: u64) {
        let Some(item) = self.project.scene().items.iter().find(|i| i.id == id).cloned() else { return };
        let mut t = self.placement(&item);
        (t.x, t.y) = (t.x + 24.0, t.y + 24.0);
        if matches!(item.kind, SourceKind::Text { .. }) {
            (t.w, t.h) = (0.0, 0.0);
        }
        let mut new = 0;
        self.edit(|p| {
            new = p.new_id();
            let copy = Item { id: new, transform: t, layout: Layout::Free, name: format!("{} copy", item.name), ..item };
            p.scene_mut().items.push(copy);
        });
        self.selected = Some(new);
    }

    /// Adds a source, asking for details first when the kind needs them.
    pub fn add_source(&mut self, kind: SourceKind) {
        let several_screens = matches!(kind, SourceKind::Screen { .. }) && list::screens().len() > 1;
        if matches!(kind, SourceKind::Game) || matches!(kind, SourceKind::Screen { .. }) && !several_screens {
            self.finish_editor(None, kind.type_name(), kind);
        } else {
            self.editor = Some(Editor::add(kind));
        }
    }

    pub fn finish_editor(&mut self, target: Option<u64>, name: &str, kind: SourceKind) {
        let name = if name.is_empty() { kind.type_name() } else { name };
        let mut selected = target;
        self.edit(|p| match target {
            Some(id) => {
                if let Some(i) = p.item_mut(id) {
                    (i.name, i.kind) = (name.to_string(), kind);
                }
            }
            None => selected = Some(p.add_item(name, kind)),
        });
        self.selected = selected;
    }

    fn toast(&mut self, tone: Tone, text: impl Into<String>, file: Option<PathBuf>) {
        let seconds = self.settings.ui.notice_seconds as u64 + if tone == Tone::Bad { 4 } else { 0 };
        self.next_toast += 1;
        self.toasts.push(Toast {
            id: self.next_toast,
            tone,
            text: t(&text.into()).into_owned(),
            file,
            until: Instant::now() + Duration::from_secs(seconds),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// Turns an engine event into a message. Returns true if it deserves attention right away.
    pub(super) fn event(&mut self, e: Event) -> bool {
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match e {
            Event::RecordingStarted(_) => {
                self.sound(system::Tone::Start);
                return false;
            }
            Event::RecordingSaved { path, note: None } => {
                self.sound(system::Tone::Stop);
                self.mention(Tone::Good, format!("Saved {}", name(&path)), Some(path));
                return false;
            }
            Event::RecordingSaved { path, note: Some(why) } => {
                self.toast(Tone::Bad, format!("{why}. Recording stopped and saved as {}", name(&path)), Some(path));
            }
            Event::ReplaySaved(path) => {
                self.sound(system::Tone::Saved);
                self.mention(Tone::Good, format!("Replay saved: {}", name(&path)), Some(path));
                return false;
            }
            Event::PartSaved(path) => {
                self.mention(Tone::Info, format!("Going on in a new file. Saved {}", name(&path)), Some(path));
                return false;
            }
            Event::Marked(at) => {
                self.mention(Tone::Good, format!("Marker added at {}", widgets::clock(at)), None);
                return false;
            }
            Event::Update(Some(u)) => {
                // Leads to a page instead of a file.
                self.toast(Tone::Info, format!("Kestrel {} is out", u.version), Some(u.page.into()));
                return false;
            }
            Event::Update(None) => {
                self.toast(Tone::Good, "You have the newest version", None);
                return false;
            }
            Event::Converted(path) => {
                self.toast(Tone::Good, format!("Converted: {}", name(&path)), Some(path));
                return false;
            }
            Event::ScreenshotSaved(path) => {
                self.mention(Tone::Good, format!("Screenshot saved: {}", name(&path)), Some(path));
                return false;
            }
            Event::StreamStarted => {
                let to = self.settings.stream.service.info().name;
                let to = if self.settings.stream.service == Service::Custom { String::new() } else { format!(" on {to}") };
                self.toast(Tone::Good, format!("You are live{to}"), None);
                return false;
            }
            Event::StreamLost => self.toast(Tone::Bad, "The stream lost its connection. Trying again.", None),
            Event::StreamEnded(None) => {
                self.toast(Tone::Info, "The stream has ended", None);
                return false;
            }
            Event::StreamEnded(Some(why)) => self.toast(Tone::Bad, format!("Not live. {why}."), None),
            Event::LowDisk(free) => {
                self.toast(Tone::Bad, format!("Only {} left on this drive", bytes(free)), None);
            }
            Event::SilentMic => {
                self.toast(Tone::Bad, "Your mic has been silent for 30 seconds. Is it on?", None);
            }
            Event::Error(text) => self.toast(Tone::Bad, text, None),
        }
        true
    }

    /// Does what a hotkey asks for. `down` is false when a held key is let go.
    pub fn act(&mut self, a: Action, down: bool) {
        if let Action::Talk(i) = a {
            return self.shared.channels[i].hold(down);
        }
        if !down {
            return;
        }
        match a {
            Action::Record if self.stats.recording => self.commands.push(Command::StopRecording),
            Action::Record => self.start_recording(),
            Action::Stream if self.stats.stream.is_some() => self.commands.push(Command::StopStream),
            Action::Stream => self.commands.push(Command::StartStream),
            Action::Pause => self.commands.push(Command::TogglePause),
            Action::Split => self.commands.push(Command::Split),
            Action::Marker => self.commands.push(Command::Marker),
            Action::SaveReplay => self.commands.push(Command::SaveReplay),
            Action::ToggleReplay => {
                self.settings.replay.enabled ^= true;
                let state = if self.settings.replay.enabled { "on" } else { "off" };
                self.toast(Tone::Info, format!("The replay buffer is {state}"), None);
            }
            Action::Screenshot => self.commands.push(Command::Screenshot(None)),
            Action::ScreenshotSource => match self.selected {
                Some(id) => self.commands.push(Command::Screenshot(Some(id))),
                None => self.toast(Tone::Bad, "Select a source to take a screenshot of it", None),
            },
            Action::TogglePreview => self.settings.ui.preview ^= true,
            Action::ResetStats => self.commands.push(Command::ResetStats),
            Action::Take => self.take(),
            Action::StudioMode => {
                self.settings.ui.studio_mode ^= true;
                let state = if self.settings.ui.studio_mode { "on" } else { "off" };
                self.toast(Tone::Info, format!("Studio mode is {state}"), None);
            }
            // Someone in the middle of a game wants viewers to see it, not the preview.
            Action::Scene(id) if self.on_air.is_some() => {
                if let Some(s) = self.project.scenes.iter().find(|s| s.id == id) {
                    self.on_air = Some(s.clone());
                    self.taking = true;
                }
            }
            Action::Scene(id) => {
                if self.project.active != id && self.project.scenes.iter().any(|s| s.id == id) {
                    self.project.active = id;
                    self.selected = None;
                    self.drag = None;
                }
            }
            Action::Item(id) => {
                let on_air = self.on_air.iter_mut().flat_map(|s| &mut s.items);
                on_air.filter(|i| i.id == id).for_each(|i| i.visible = !i.visible);
                self.edit(|p| {
                    let mut items = p.scenes.iter_mut().flat_map(|s| &mut s.items);
                    if let Some(i) = items.find(|i| i.id == id) {
                        i.visible = !i.visible;
                    }
                });
            }
            Action::Mute(i) => {
                let c = &mut self.settings.audio.channels[i];
                c.muted = !c.muted;
                let state = if c.muted { "muted" } else { "on" };
                self.toast(Tone::Info, format!("{} is {state}", CHANNEL_NAMES[i].0), None);
            }
            Action::Talk(_) => {}
        }
    }

    /// Stops the recording, or asks first if that is what the user wants.
    pub fn stop_clicked(&mut self) {
        if self.settings.ui.confirm_stop {
            self.confirm_stop = true;
        } else {
            self.commands.push(Command::StopRecording);
        }
    }

    /// Goes live or ends the stream, asking first where the user wants that.
    pub fn live_clicked(&mut self) {
        let t = &self.settings.stream;
        match &self.stats.stream {
            // Ending is under way or not live yet: a click means right now.
            Some(l) if l.stopping || l.seconds == 0.0 || !t.confirm_stop => self.commands.push(Command::StopStream),
            None if !t.ready() => {
                self.page = Page::Settings;
                self.section = Section::Stream;
                self.search.clear();
                self.toast(Tone::Info, "Pick your service and paste your stream key first", None);
            }
            None if !t.confirm_start => self.commands.push(Command::StartStream),
            _ => self.confirm_live = true,
        }
    }

    /// Colors of outlines and meters.
    pub fn signals(&self) -> Signals {
        let c = &self.palette;
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        let hex = |v: u32| rgb(theme::hex(v));
        let of = |selected, cropped, hovered, quiet, good, loud| Signals {
            selected: hex(selected),
            cropped: hex(cropped),
            hovered: hex(hovered),
            quiet: hex(quiet),
            good: hex(good),
            loud: hex(loud),
        };
        match self.settings.ui.colors {
            ColorPreset::Theme => Signals {
                selected: rgb(c.accent),
                cropped: rgb(c.accent2),
                hovered: rgb(mix(c.accent, Color32::WHITE, 0.35)),
                ..Default::default()
            },
            ColorPreset::BlueOrange => of(0xe69f00, 0x0072b2, 0x56b4e9, 0x0072b2, 0x56b4e9, 0xe66100),
            ColorPreset::TealRed => of(0xe03131, 0x0aa39a, 0xf28cb1, 0x0aa39a, 0xbfd8d6, 0xe03131),
            ColorPreset::HighContrast => of(0xffff00, 0x00ffff, 0xffffff, 0x00ff00, 0xffff00, 0xff3030),
            ColorPreset::Custom => self.settings.ui.custom_colors,
        }
    }

    /// Our own processor and memory use, refreshed once a second.
    pub fn usage(&mut self) -> Usage {
        if self.usage.1.elapsed() >= Duration::from_secs(1) || self.usage.0.memory == 0 {
            self.usage = (self.meter.read(), Instant::now());
        }
        self.usage.0
    }
}

pub fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

/// Opens a web page in the user's browser.
/// Looks for a new version in the background. A check the user asked for always answers.
pub fn look_for_updates(s: &mut Studio, asked: bool) {
    let Some(source) = crate::update::SOURCE else { return };
    let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    let ui = &mut s.settings.ui;
    if !asked && (ui.updates == Updates::Off || ui.updates_checked == day) {
        return;
    }
    ui.updates_checked = day;
    let (shared, channel) = (s.shared.clone(), ui.updates);
    std::thread::spawn(move || match crate::update::check(source, channel) {
        Ok(None) if !asked => {}
        Ok(found) => shared.emit(Event::Update(found)),
        Err(e) if asked => shared.emit(Event::Error(e)),
        Err(_) => {}
    });
}

pub fn open_page(url: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
    }
}

/// Opens Explorer with the file selected.
fn reveal(path: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
}

/// Draws one frame of the interface.
pub(super) fn layout(ui: &mut Ui, s: &mut Studio) {
    let c = s.palette;
    let full = ui.max_rect();
    skin::begin(ui.ctx(), &c);
    art::begin(ui.ctx(), &c);
    aero::backdrop(ui.painter(), full, &c);
    shortcuts(ui, s);

    s.tick();
    if let Some(at) = s.countdown {
        let left = at.saturating_duration_since(Instant::now()).as_millis() as u64;
        ui.ctx().request_repaint_after(Duration::from_millis(left % 1000 + 5));
    }

    let labels = s.settings.ui.nav_labels;
    let wide = if c.look.skin == Skin::Dash && labels { 128.0 } else { 72.0 };
    let right = s.settings.ui.nav_right;
    let x = if right { full.right() - 12.0 - wide } else { full.left() + 12.0 };
    let rail = Rect::from_min_size(pos2(x, full.top() + 12.0), vec2(wide, full.height() - 24.0));
    let before = s.page;
    navigation(ui, s, rail);
    let body = if right {
        Rect::from_min_max(rail.left_top() - vec2(rail.left() - full.left() - 12.0, 0.0), pos2(rail.left() - 12.0, rail.bottom()))
    } else {
        Rect::from_min_max(pos2(rail.right() + 12.0, rail.top()), full.max - vec2(12.0, 12.0))
    };
    // Pages arrive from the side they lie on.
    let slide = Id::unique("page slide");
    if s.page != before {
        ui.ctx().data_mut(|d| d.insert_temp(slide, if s.page as u8 > before as u8 { 1.0f32 } else { -1.0 }));
    }
    let from: f32 = ui.ctx().data(|d| d.get_temp(slide)).unwrap_or(1.0);
    let arrived = motion::enter(ui.ctx(), Id::unique("page"), s.page as u64, 0.26);
    let body = body.translate(vec2(0.0, (36.0 * from * (1.0 - arrived)).round()));
    match s.page {
        Page::Studio => studio(ui, s, body),
        Page::Themes => themes_page::show(ui, s, body),
        Page::Settings => settings::show(ui, s, body),
    }
    editor::show(ui, s);
    if s.confirm_quit {
        quit_dialog(ui, s);
    } else if s.confirm_stop {
        stop_dialog(ui, s);
    } else if s.confirm_live {
        live_dialog(ui, s);
    }
    if s.page != Page::Settings || s.section != Section::Stream && s.search.is_empty() {
        (s.stream_key, s.show_key) = (None, false);
    }
    toasts(ui, s, full);
}

fn shortcuts(ui: &Ui, s: &mut Studio) {
    use egui::gui_zoom::kb_shortcuts as zoom;
    let u = &mut s.settings.ui;
    let pressed = |k| ui.input_mut(|i| i.consume_shortcut(&k));
    if pressed(zoom::ZOOM_IN) || pressed(zoom::ZOOM_IN_SECONDARY) {
        u.scale = (u.scale + 10).min(150);
    } else if pressed(zoom::ZOOM_OUT) {
        u.scale = u.scale.saturating_sub(10).max(80);
    } else if pressed(zoom::ZOOM_RESET) {
        u.scale = 100;
    }
    if ui.ctx().egui_wants_keyboard_input() || s.editor.is_some() || s.capturing.is_some() {
        return;
    }
    let (undo, redo) = ui.input(|i| {
        let z = i.modifiers.ctrl && i.key_pressed(Key::Z);
        (z && !i.modifiers.shift, z && i.modifiers.shift || i.modifiers.ctrl && i.key_pressed(Key::Y))
    });
    if undo {
        s.history.undo(&mut s.project);
    }
    if redo {
        s.history.redo(&mut s.project);
    }
}

fn navigation(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let pages = [
        (Page::Studio, Icon::Studio, "Studio", Hue::Blue),
        (Page::Themes, Icon::Themes, "Themes", Hue::Pink),
        (Page::Settings, Icon::Settings, "Settings", Hue::Steel),
    ];
    skin::pane(ui.painter(), &c, rect, Pane::Rail);
    let labels = s.settings.ui.nav_labels;
    let dash = c.look.skin == Skin::Dash && labels;
    let place = |n: f32| {
        if dash {
            return Rect::from_min_size(rect.min + vec2(0.0, 2.0 + n * 134.0), vec2(rect.width(), 122.0));
        }
        if !labels {
            return Rect::from_center_size(pos2(rect.center().x, rect.top() + 33.0 + n * 56.0), vec2(52.0, 50.0));
        }
        Rect::from_center_size(pos2(rect.center().x, rect.top() + 41.0 + n * 72.0), vec2(62.0, 66.0))
    };
    // One highlight that glides to the chosen page.
    let chosen = motion::follow(ui.ctx(), Id::unique("nav highlight"), s.page as u8 as f32, 0.26);
    if !dash {
        skin::row(ui.painter(), &c, place(chosen), 0.0, 1.0);
    }
    for (n, (page, glyph, name, hue)) in pages.into_iter().enumerate() {
        let r = place(n as f32);
        let hit = ui.interact(r, Id::unique(("nav", n)), Sense::click());
        hit.widget_info(|| WidgetInfo::selected(Role::Button, true, s.page == page, name));
        let on = (1.0 - (chosen - n as f32).abs()).max(0.0);
        let (h, press) = (motion::hover(ui, &hit), motion::press(ui, &hit));
        if dash {
            skin::big_tile(ui.painter(), &c, r, glyph, hue, &t(name), h, on, press);
        } else {
            skin::row(ui.painter(), &c, r, h * (1.0 - on), 0.0);
            let up = if labels { 9.0 } else { 0.0 };
            let tile = Rect::from_center_size(r.center() - vec2(0.0, up), Vec2::splat(34.0 + 1.5 * h - 1.5 * press));
            let c = skin::on_row(&c, on);
            art::tile(ui.painter(), &c, tile, glyph, hue, 1.0, on);
            let ink = mix(c.muted, c.text, on.max(h));
            if labels {
                ui.painter().text(r.center() + vec2(0.0, 21.0), Align2::CENTER_CENTER, t(name), bold(11.5), ink);
            }
        }
        let hit = if labels { hit } else { hit.on_hover_text(&*t(name)) };
        if hit.clicked() {
            s.page = page;
            s.capturing = None;
            if page == Page::Settings {
                // Devices may have been plugged in since the last visit.
                s.devices = None;
            }
        }
    }
    // Recording and streaming stay visible on every page.
    if let Some(l) = &s.stats.stream {
        let at = pos2(rect.center().x, rect.bottom() - if s.stats.recording { 88.0 } else { 44.0 });
        let on = l.status == crate::stream::Status::Live;
        let tag = Rect::from_center_size(at, vec2(38.0, 17.0));
        ui.painter().rect_filled(tag, 5.0, if on { panels::LIVE } else { c.warn });
        let ink = if on { Color32::WHITE } else { theme::readable_on(c.warn) };
        ui.painter().text(at, Align2::CENTER_CENTER, t("LIVE"), bold(11.0), ink);
        let time = widgets::clock(l.seconds);
        ui.painter().text(at + vec2(0.0, 18.0), Align2::CENTER_CENTER, time, regular(11.0), c.text);
    }
    if s.stats.recording {
        let at = pos2(rect.center().x, rect.bottom() - 44.0);
        ui.painter().circle_filled(at, 5.0, if s.stats.paused { c.warn } else { c.danger });
        let time = widgets::clock(s.stats.seconds);
        ui.painter().text(at + vec2(0.0, 18.0), Align2::CENTER_CENTER, time, regular(11.0), c.text);
    }
}

fn studio(ui: &mut Ui, s: &mut Studio, rect: Rect) {
    let c = s.palette;
    let dock_height = match s.settings.ui.dock {
        DockSize::Small => (rect.height() * 0.24).clamp(186.0, 222.0),
        DockSize::Normal => (rect.height() * 0.305).clamp(222.0, 290.0),
        DockSize::Tall => (rect.height() * 0.4).clamp(250.0, 420.0),
    };
    let strip = Rect::from_min_size(rect.min, vec2(rect.width(), 38.0));
    skin::pane(ui.painter(), &c, strip, Pane::Bar);
    let bar = strip.shrink2(vec2(14.0, 3.0));
    let stage = Rect::from_min_max(pos2(rect.left(), strip.bottom() + 12.0), pos2(rect.right(), rect.bottom() - dock_height - 12.0));

    skin::heading(ui.painter(), &c, bar.left_center(), &s.project.scene().name, 16.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().id_salt("bar").max_rect(bar).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_enabled_ui(s.history.can_redo(), |ui| {
            if icon_button(ui, &c, icons::REDO, "Redo (Ctrl+Y)", false).clicked() {
                s.history.redo(&mut s.project);
            }
        });
        ui.add_enabled_ui(s.history.can_undo(), |ui| {
            if icon_button(ui, &c, icons::UNDO, "Undo (Ctrl+Z)", false).clicked() {
                s.history.undo(&mut s.project);
            }
        });
        ui.add_space(8.0);
        let on = s.settings.ui.studio_mode;
        if icon_button(ui, &c, icons::STUDIO_MODE, "Studio mode: prepare a scene before viewers see it", on).clicked() {
            s.settings.ui.studio_mode = !on;
        }
        let stats = s.settings.ui.show_stats;
        if icon_button(ui, &c, icons::STATS, "Statistics", stats).clicked() {
            s.settings.ui.show_stats = !stats;
        }
        if icon_button(ui, &c, icons::CAMERA, "Take a screenshot", false).clicked() {
            s.commands.push(Command::Screenshot(None));
        }
        if s.stats.recording {
            ui.add_enabled_ui(!s.stats.paused, |ui| {
                if icon_button(ui, &c, icons::SPLIT, "Continue in a new file", false).clicked() {
                    s.commands.push(Command::Split);
                }
            });
            if icon_button(ui, &c, icons::FLAG, "Add a chapter marker", false).clicked() {
                s.commands.push(Command::Marker);
            }
        }
    });
    if s.settings.ui.preview && s.on_air.is_some() {
        two_scenes(ui, s, stage);
    } else if s.settings.ui.preview {
        preview::show(ui, s, stage);
    } else {
        preview::resting(ui, s, stage);
    }

    let gap = 12.0;
    let dock = Rect::from_min_max(pos2(rect.left(), rect.bottom() - dock_height), rect.max);
    let u = &s.settings.ui;
    let shares = [if u.show_scenes { 19.0 } else { 0.0 }, if u.show_sources { 28.0 } else { 0.0 }, if u.show_mixer { 27.0 } else { 0.0 }];
    let others = shares.iter().filter(|s| **s > 0.0).count() as f32;
    // The record button keeps a sensible width, and the rest share what is left.
    let free = dock.width() - gap * others;
    let main = (free * 26.0 / (26.0 + shares.iter().sum::<f32>())).min(420.0);
    let unit = (free - main) / shares.iter().sum::<f32>().max(1.0);
    let mut x = if others > 0.0 { dock.left() } else { dock.center().x - main / 2.0 };
    let mut cell = |width: f32| {
        let r = Rect::from_min_size(pos2(x, dock.top()), vec2(width, dock.height()));
        x = r.right() + if width > 0.0 { gap } else { 0.0 };
        r
    };
    let [a, b, m] = shares.map(|s| cell(s * unit));
    let d = cell(main);
    if shares[0] > 0.0 {
        panels::scenes(ui, s, a);
    }
    if shares[1] > 0.0 {
        panels::sources(ui, s, b);
    }
    if shares[2] > 0.0 {
        panels::mixer(ui, s, m);
    }
    panels::controls(ui, s, d);
}

/// Studio mode: the scene being prepared, the one on the air, and the way from here to there.
fn two_scenes(ui: &mut Ui, s: &mut Studio, area: Rect) {
    let c = s.palette;
    const MIDDLE: f32 = 132.0;
    let half = (area.width() - MIDDLE) / 2.0;
    let pane = |x: f32| Rect::from_min_size(pos2(x, area.top() + 26.0), vec2(half, area.height() - 26.0));
    let (left, right) = (pane(area.left()), pane(area.right() - half));
    preview::show(ui, s, left);
    preview::program(ui, s, right);

    let on_air = s.on_air.as_ref().map(|a| a.name.clone()).unwrap_or_default();
    let busy = s.stats.recording || s.stats.stream.is_some();
    let place = |r: Rect| preview::fitted(r, s.project.canvas).center_top() - vec2(0.0, 15.0);
    for (r, text, dot) in [(left, "Preview".to_string(), None), (right, format!("On the air: {on_air}"), busy.then_some(c.danger))] {
        let at = place(r);
        let label = ui.painter().layout_no_wrap(t(&text).into_owned(), bold(13.0), c.text);
        let back = Rect::from_center_size(at, label.size() + vec2(if dot.is_some() { 42.0 } else { 26.0 }, 8.0));
        skin::pane(ui.painter(), &c, back, Pane::Float);
        let shift = if let Some(color) = dot {
            ui.painter().circle_filled(back.left_center() + vec2(15.0, 0.0), 4.0, color);
            8.0
        } else {
            0.0
        };
        ui.painter().galley(at - label.size() / 2.0 + vec2(shift, 0.0), label, c.text);
    }

    let middle = Rect::from_center_size(area.center() + vec2(0.0, 13.0), vec2(MIDDLE - 12.0, 196.0));
    skin::pane(ui.painter(), &c, middle, Pane::Box);
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().id_salt("take").max_rect(middle.shrink(9.0)).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let key = s.settings.hotkeys.first(Action::Take).to_string();
        let r = widgets::button(ui, &c, None, "Go on air", Kind::Primary);
        let hint = if key.is_empty() { "Viewers get to see the preview".to_string() } else { key };
        if r.on_hover_text(&*t(&hint)).clicked() {
            s.take();
        }
        transition_picker(ui, s, 96.0);
    });
}

/// How scenes change, in a narrow column.
pub fn transition_picker(ui: &mut Ui, s: &mut Studio, width: f32) {
    let (c, t) = (s.palette, &mut s.settings.transition);
    settings::choose(ui, "Transition", width, &mut t.kind, &TransitionKind::ALL);
    ui.add_enabled_ui(t.kind != TransitionKind::Cut, |ui| {
        let r = ui.add(egui::DragValue::new(&mut t.ms).range(50..=5000).speed(5.0).suffix(" ms"));
        r.widget_info(|| WidgetInfo::labeled(Role::SpinButton, true, "Transition length"));
    });
    ui.add_enabled_ui(t.kind.has_direction(), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let all = [
                (Direction::Left, Glyph::Left, "To the left"),
                (Direction::Up, Glyph::Up, "Up"),
                (Direction::Down, Glyph::Down, "Down"),
                (Direction::Right, Glyph::Right, "To the right"),
            ];
            ui.add_space((ui.available_width() - 104.0).max(0.0) / 2.0);
            for (d, glyph, tip) in all {
                ui.scope(|ui| {
                    ui.set_max_width(26.0);
                    if widgets::small_icon(ui, &c, glyph, tip, t.direction == d).clicked() {
                        t.direction = d;
                    }
                });
            }
        });
    });
}

fn stop_dialog(ui: &mut Ui, s: &mut Studio) {
    let c = s.palette;
    if !s.stats.recording {
        s.confirm_stop = false;
        return;
    }
    let modal = widgets::modal(ui.ctx(), "stop", |ui| {
        ui.set_width(340.0);
        ui.add_space(4.0);
        skin::question(ui, &c, "Stop recording?");
        ui.label(&*t(&format!("{} recorded so far. The file is saved.", widgets::clock(s.stats.seconds))));
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::answer(ui, &c, "Stop", Kind::Primary).clicked() {
                s.commands.push(Command::StopRecording);
                s.confirm_stop = false;
            }
            if widgets::answer(ui, &c, "Keep going", Kind::Normal).clicked() {
                s.confirm_stop = false;
            }
        });
    });
    if modal.should_close() {
        s.confirm_stop = false;
    }
}

fn live_dialog(ui: &mut Ui, s: &mut Studio) {
    let c = s.palette;
    let name = s.settings.stream.service.info().name;
    let (title, text, yes, no, command) = match &s.stats.stream {
        Some(l) => (
            "End the stream?".to_string(),
            format!("You have been live for {}.", widgets::clock(l.seconds)),
            "End stream",
            "Stay live",
            Command::StopStream,
        ),
        None => (
            "Go live now?".to_string(),
            format!("Everything in this scene goes out to {name}."),
            "Go live now",
            "Not yet",
            Command::StartStream,
        ),
    };
    let modal = widgets::modal(ui.ctx(), "live", |ui| {
        ui.set_width(340.0);
        ui.add_space(4.0);
        skin::question(ui, &c, &title);
        ui.label(&*t(&text));
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::answer(ui, &c, yes, Kind::Primary).clicked() {
                s.commands.push(command);
                s.confirm_live = false;
            }
            if widgets::answer(ui, &c, no, Kind::Normal).clicked() {
                s.confirm_live = false;
            }
        });
    });
    if modal.should_close() {
        s.confirm_live = false;
    }
}

fn quit_dialog(ui: &mut Ui, s: &mut Studio) {
    let c = s.palette;
    let modal = widgets::modal(ui.ctx(), "quit", |ui| {
        ui.set_width(340.0);
        ui.add_space(4.0);
        let live = s.stats.stream.is_some();
        let title = if live { "You are still live" } else { "You are still recording" };
        skin::question(ui, &c, title);
        ui.label(&*t(match (live, s.stats.recording) {
            (true, true) => "Quitting ends the stream. The recording is saved.",
            (true, false) => "Quitting ends the stream.",
            _ => "Quitting stops the recording and saves it.",
        }));
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            s.quit = widgets::answer(ui, &c, "Stop and quit", Kind::Primary).clicked();
            if widgets::answer(ui, &c, if s.stats.stream.is_some() { "Stay live" } else { "Keep recording" }, Kind::Normal).clicked() {
                s.confirm_quit = false;
            }
        });
    });
    if modal.should_close() {
        s.confirm_quit = false;
    }
}

fn toasts(ui: &mut Ui, s: &mut Studio, full: Rect) {
    let c = s.palette;
    let now = Instant::now();
    s.toasts.retain(|t| t.until > now);
    let mut dismissed = None;
    let corner = s.settings.ui.notices;
    let (left, low) = (matches!(corner, Corner::TopLeft | Corner::BottomLeft), matches!(corner, Corner::BottomLeft | Corner::BottomRight));
    // Clear of the buttons in the top bar.
    let mut y = if low { full.bottom() - 18.0 } else { full.top() + 62.0 };
    for t in s.toasts.iter().rev() {
        let slide = motion::follow_from(ui.ctx(), Id::unique(("toast", t.id)), 0.0, 1.0, 0.3);
        let (glyph, tint) = match t.tone {
            Tone::Good => (icons::CHECK, c.good),
            Tone::Info => (icons::INFO, c.accent_text()),
            Tone::Bad => (icons::WARNING, c.warn),
        };
        let actions = if t.file.is_some() { 74.0 } else { 0.0 };
        let galley = ui.painter().layout(t.text.clone(), regular(13.5), c.text, 270.0 - actions * 0.4);
        let size = vec2(380.0, (galley.size().y + 24.0).max(50.0));
        if low {
            y -= size.y;
        }
        let x = (size.x + 18.0) * slide;
        let at = pos2(if left { full.left() - size.x + x } else { full.right() - x }, y);
        let area = egui::Area::new(Id::unique(("toast area", t.id))).order(Order::Tooltip).fixed_pos(at).constrain(false);
        area.show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            skin::pane(ui.painter(), &c, rect, Pane::Float);
            icon(ui.painter(), rect.left_center() + vec2(22.0, 0.0), glyph, 15.0, tint);
            ui.painter().galley(pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, c.text);
            let x = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), Vec2::splat(30.0));
            ui.scope_builder(egui::UiBuilder::new().id_salt("close").max_rect(x), |ui| {
                if icon_button(ui, &c, icons::CLOSE, "Dismiss", false).clicked() {
                    dismissed = Some(t.id);
                }
            });
            if let Some(f) = &t.file {
                let x = Rect::from_center_size(rect.right_center() - vec2(54.0, 0.0), Vec2::splat(30.0));
                ui.scope_builder(egui::UiBuilder::new().id_salt("show").max_rect(x), |ui| {
                    let page = f.to_str().filter(|f| f.starts_with("https://"));
                    let (glyph, tip) =
                        if page.is_some() { (icons::GLOBE, "Open the download page") } else { (icons::FOLDER, "Show in folder") };
                    if icon_button(ui, &c, glyph, tip, false).clicked() {
                        page.map_or_else(|| reveal(f), open_page);
                        dismissed = Some(t.id);
                    }
                });
            }
        });
        y += if low { -10.0 } else { size.y + 10.0 };
    }
    if let Some(id) = dismissed {
        s.toasts.retain(|t| t.id != id);
    }
    if let Some(next) = s.toasts.iter().map(|t| t.until).min() {
        ui.ctx().request_repaint_after(next.saturating_duration_since(now) + Duration::from_millis(10));
    }
}

pub(super) fn style(palette: &Palette, animations: bool) -> egui::Style {
    let mut style = egui::Style::default();
    palette.apply(&mut style, animations);
    style.text_styles = [
        (TextStyle::Small, regular(12.0)),
        (TextStyle::Body, regular(14.0)),
        (TextStyle::Button, regular(14.0)),
        (TextStyle::Monospace, regular(13.0)),
        (TextStyle::Heading, bold(20.0)),
    ]
    .into();
    style
}

pub(super) fn fonts(face: Typeface) -> FontDefinitions {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut f = FontDefinitions::empty();
    let (regular, bold) = match face {
        Typeface::SegoeUi => ("segoeui.ttf", "seguisb.ttf"),
        Typeface::Bahnschrift => ("bahnschrift.ttf", "bahnschrift.ttf"),
        Typeface::Calibri => ("calibri.ttf", "calibrib.ttf"),
        Typeface::Tahoma => ("tahoma.ttf", "tahomabd.ttf"),
        Typeface::Trebuchet => ("trebuc.ttf", "trebucbd.ttf"),
        Typeface::Verdana => ("verdana.ttf", "verdanab.ttf"),
        Typeface::Consolas => ("consola.ttf", "consolab.ttf"),
    };
    // Letters a font lacks come from the ones after it.
    for (name, files) in [
        ("regular", &[regular, "segoeui.ttf", "arial.ttf"][..]),
        ("bold", &[bold, "seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]),
        ("spare", if face == Typeface::SegoeUi { &[] } else { &["segoeui.ttf"] }),
        ("symbols", &["seguisym.ttf"]),
    ] {
        if let Some((file, data)) = files.iter().find_map(|n| Some((*n, std::fs::read(dir.join(n)).ok()?))) {
            let mut data = FontData::from_owned(data);
            if file == "bahnschrift.ttf" && name == "bold" {
                data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", 600.0)]);
            }
            f.font_data.insert(name.into(), Arc::new(data));
        }
    }
    for (family, order) in [
        (FontFamily::Proportional, ["regular", "spare", "symbols"]),
        (FontFamily::Monospace, ["regular", "spare", "symbols"]),
        (FontFamily::Name("bold".into()), ["bold", "regular", "spare"]),
    ] {
        let list = order.iter().filter(|n| f.font_data.contains_key(**n)).map(|n| n.to_string()).collect();
        f.families.insert(family, list);
    }
    f
}

enum Wake {
    Engine,
    Interface,
    Hotkey(Action, bool),
}

/// What exists only while the window does.
struct Shell {
    window: Arc<Window>,
    hwnd: isize,
    renderer: Renderer,
    input: egui_winit::State,
}

struct App {
    proxy: EventLoopProxy<Wake>,
    ctx: egui::Context,
    gpu: Gpu,
    engine: Engine,
    hotkeys: Listener,
    studio: Studio,
    shell: Option<Shell>,
    data: PathBuf,
    /// Last state handed to the engine and to disk.
    sent: Sent,
    saved: (Project, Settings),
    save_at: Option<Instant>,
    /// When to hand memory back after being minimized.
    rest_at: Option<Instant>,
    preview: Option<u32>,
    seen_info: u64,
    seen_canvas: u64,
    /// When the interface must be laid out again.
    next_ui: Option<Instant>,
    /// When live content must be redrawn even without news from the engine.
    next_live: Option<Instant>,
    next_look: Instant,
    minimized: bool,
    covered: bool,
    levels: [Level; CHANNELS],
    peak_age: [f32; CHANNELS],
    /// Hotkeys as last handed to the listener.
    listening: (Hotkeys, crate::model::HotkeyFocus),
    /// Window and process options already applied.
    typeface: Typeface,
    on_top: bool,
    autostart: bool,
    /// Whether the window still has to fill the screen once it shows.
    fill_screen: bool,
    hidden: bool,
    priority: Priority,
    last_draw: Instant,
    /// Theme change in progress: the old colors and when it began.
    /// When the picture of the last page or theme began to fade.
    fading: Option<Instant>,
    /// The theme, page and section on the screen.
    shown: Option<(String, Page, Section)>,
    styled_theme: String,
    target: Palette,
    styled: Option<(Palette, bool)>,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = store::data_dir();
    let (mut settings, bad_settings) = store::load::<Settings>(&data.join("settings.json"));
    let (mut project, bad_project) = store::load::<Project>(&data.join("project.json"));
    settings.sanitize();
    project.sanitize();
    let (w, h) = settings.video.canvas_size();
    project.set_canvas(w, h);
    set_priority(settings.ui.priority);

    let event_loop = EventLoop::<Wake>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let gpu = Gpu::new()?;
    let p = proxy.clone();
    let engine = Engine::start(&gpu, settings.clone(), project.scene().clone(), move || {
        let _ = p.send_event(Wake::Engine);
    });
    let p = proxy.clone();
    let listening = (existing(&project, &settings), settings.ui.hotkey_focus);
    let hotkeys = Listener::start(listening.0.clone(), listening.1, move |a, down| {
        let _ = p.send_event(Wake::Hotkey(a, down));
    });
    let p = proxy.clone();
    let waker = move || {
        let _ = p.send_event(Wake::Interface);
    };
    let refused = hotkeys.refused.clone();
    let mut studio = Studio::new(project.clone(), settings.clone(), engine.shared.clone(), refused, Arc::new(waker));
    let palette = studio.palette;
    let studio_priority = studio.settings.ui.priority;
    if bad_settings || bad_project {
        let text = "A settings file was damaged, so defaults were loaded. The old file was kept.";
        studio.toast(Tone::Info, text, None);
    }
    // For shortcuts and scripts.
    let asked = |flag: &str| std::env::args().any(|a| a == flag);
    if asked("--startrecording") {
        studio.commands.push(Command::StartRecording);
    }
    if asked("--startstreaming") {
        studio.commands.push(Command::StartStream);
    }
    let ctx = egui::Context::default();
    let typeface = settings.ui.typeface;
    ctx.set_fonts(fonts(typeface));
    // The size is a setting here, so egui must not change it on its own.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    let now = Instant::now();
    let mut app = App {
        proxy,
        ctx,
        gpu,
        engine,
        hotkeys,
        studio,
        shell: None,
        data,
        sent: Sent::new(&project, &settings),
        saved: (project, settings),
        save_at: None,
        rest_at: None,
        preview: None,
        seen_info: 0,
        seen_canvas: 0,
        next_ui: Some(now),
        next_live: None,
        next_look: now,
        minimized: false,
        covered: false,
        levels: Default::default(),
        peak_age: [0.0; CHANNELS],
        listening,
        typeface,
        on_top: false,
        autostart: false,
        fill_screen: false,
        hidden: false,
        priority: studio_priority,
        last_draw: now,
        fading: None,
        target: palette,
        styled: None,
        styled_theme: String::new(),
        shown: None,
    };
    event_loop.run_app(&mut app)?;
    app.remember_window();
    app.save();
    // Dropping the engine finishes any recording that is still open.
    drop(app);
    Ok(())
}

/// The hotkeys of actions that exist. Others stay saved, but must not take keys from anyone.
fn existing(p: &Project, s: &Settings) -> Hotkeys {
    let ids: BTreeSet<String> = hotkeys::actions(p, s).into_iter().map(|a| a.1.id()).collect();
    Hotkeys(s.hotkeys.0.iter().filter(|(id, _)| ids.contains(*id)).map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn set_priority(p: Priority) {
    let class = match p {
        Priority::High => HIGH_PRIORITY_CLASS,
        Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        Priority::Normal => NORMAL_PRIORITY_CLASS,
        Priority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
        Priority::Idle => IDLE_PRIORITY_CLASS,
    };
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), class);
    }
}

/// The app icon.
fn app_icon() -> Option<WindowIcon> {
    const N: usize = 64;
    let px = crate::icon::render(N);
    WindowIcon::from_rgba(px, N as u32, N as u32).ok()
}

impl App {
    fn create(&mut self, event_loop: &ActiveEventLoop) -> Result<Shell, Box<dyn std::error::Error>> {
        let attributes = Window::default_attributes()
            .with_title("Kestrel")
            .with_inner_size(LogicalSize::new(1320.0, 860.0))
            .with_min_inner_size(LogicalSize::new(980.0, 640.0))
            .with_window_icon(app_icon())
            // Shown after the first frame, so it never flashes white.
            .with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes)?);
        let RawWindowHandle::Win32(h) = window.window_handle()?.as_raw() else {
            return Err("unexpected window type".into());
        };
        let hwnd = h.hwnd.get();
        let ui = &self.studio.settings.ui;
        if let Some(([left, top, right, bottom], filled)) = ui.window.filter(|_| ui.remember_window) {
            // Windows itself moves it back into view if that screen is gone.
            let place = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE.0 as u32,
                rcNormalPosition: RECT { left, top, right, bottom },
                ..Default::default()
            };
            unsafe {
                let _ = SetWindowPlacement(HWND(hwnd as _), &place);
            }
            self.fill_screen = filled;
        }
        let size = window.inner_size();
        let renderer = Renderer::new(&self.gpu, hwnd, (size.width, size.height))?;
        let scale = Some(window.scale_factor() as f32);
        let input = egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &window, scale, None, Some(16384));
        Ok(Shell { window, hwnd, renderer, input })
    }

    fn request_ui(&mut self) {
        self.next_ui = Some(Instant::now());
        self.redraw();
    }

    fn redraw(&self) {
        if let Some(s) = self.shell.as_ref().filter(|_| !self.minimized) {
            s.window.request_redraw();
        }
    }

    /// Collects news from the engine. Runs even while minimized.
    fn sync_from_engine(&mut self) {
        let events = std::mem::take(&mut *self.studio.shared.events.lock());
        let mut urgent = false;
        let any = !events.is_empty();
        for e in events {
            urgent |= self.studio.event(e);
        }
        if urgent {
            self.flash();
        }
        let info = self.studio.shared.info_version.load(Relaxed);
        if any || info != self.seen_info {
            self.seen_info = info;
            self.studio.stats = self.studio.shared.stats.lock().clone();
            self.studio.items = self.studio.shared.items.lock().clone();
            self.request_ui();
        }
        let canvas = self.studio.shared.canvas_version.load(Relaxed);
        if canvas != self.seen_canvas {
            self.seen_canvas = canvas;
            self.redraw();
        }
    }

    /// Hands changed state to the engine and schedules a save.
    fn sync_to_engine(&mut self) {
        self.sync_hotkeys();
        let engine = &self.engine;
        if self.studio.sync(&mut self.sent, |c| engine.send(c)) {
            self.save_at = Some(Instant::now() + Duration::from_millis(800));
        }
        self.update_preview();
    }

    fn sync_hotkeys(&mut self) {
        let s = &self.studio;
        self.hotkeys.typing.store(self.ctx.egui_wants_keyboard_input(), Relaxed);
        let changed = s.settings != self.sent.settings || s.project != self.sent.project;
        let paused = s.capturing.is_some();
        if !changed && !paused && !self.listening.0.0.is_empty() {
            return;
        }
        // While a new hotkey is being set, the old ones must reach us as plain keys.
        let keys = if paused { Hotkeys(Default::default()) } else { existing(&s.project, &s.settings) };
        let want = (keys, s.settings.ui.hotkey_focus);
        if want != self.listening {
            self.hotkeys.update(&want.0, want.1);
            self.listening = want;
            // Shows whether Windows accepted them.
            self.ctx.request_repaint_after(Duration::from_millis(150));
            let soon = Instant::now() + Duration::from_millis(150);
            self.next_ui = Some(self.next_ui.map_or(soon, |t| t.min(soon)));
        }
    }

    fn update_preview(&mut self) {
        let showing = self.studio.page == Page::Studio && self.studio.settings.ui.preview;
        let visible = !self.minimized && !self.covered && showing;
        // Meters and preview exist only on the studio page.
        let want = visible.then_some(self.studio.settings.ui.preview_fps);
        if want != self.preview {
            self.preview = want;
            self.engine.send(Command::Preview(want));
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        let now = (self.studio.project.clone(), self.studio.settings.clone());
        if now == self.saved {
            return;
        }
        let result = store::save(&self.data.join("project.json"), &now.0)
            .and_then(|_| store::save(&self.data.join("settings.json"), &now.1));
        match result {
            Ok(()) => self.saved = now,
            Err(e) => self.studio.toast(Tone::Bad, format!("Settings could not be saved: {e}"), None),
        }
    }

    fn flash(&self) {
        if let Some(s) = self.shell.as_ref().filter(|s| !s.window.has_focus()) {
            let info = FLASHWINFO {
                cbSize: size_of::<FLASHWINFO>() as u32,
                hwnd: HWND(s.hwnd as _),
                dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                uCount: 3,
                dwTimeout: 0,
            };
            unsafe {
                let _ = FlashWindowEx(&info);
            }
        }
    }

    /// Notes where the window is, for the next start.
    fn remember_window(&mut self) {
        let Some(s) = self.shell.as_ref().filter(|_| self.studio.settings.ui.remember_window) else { return };
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if unsafe { GetWindowPlacement(HWND(s.hwnd as _), &mut place) }.is_ok() {
            let r = place.rcNormalPosition;
            let filled = place.showCmd == SW_SHOWMAXIMIZED.0 as u32 || place.flags.contains(WPF_RESTORETOMAXIMIZED) && s.window.is_minimized() == Some(true);
            self.studio.settings.ui.window = Some(([r.left, r.top, r.right, r.bottom], filled));
        }
    }

    /// Applies the colors to egui and the title bar.
    fn style(&mut self) {
        let ui = &self.studio.settings.ui;
        crate::lang::choose(ui.language);
        let target = theme::dressed(ui);
        if target != self.target {
            self.target = target;
            self.studio.palette = target;
        }
        if ui.typeface != self.typeface {
            self.typeface = ui.typeface;
            self.ctx.set_fonts(fonts(ui.typeface));
        }
        if let Some(s) = &self.shell {
            // Never so large that the smallest layout no longer fits.
            let size = s.window.inner_size().to_logical::<f32>(s.window.scale_factor());
            let most = (size.width / 980.0).min(size.height / 640.0).max(1.0);
            self.ctx.set_zoom_factor((ui.scale as f32 / 100.0).min(most));
            if ui.on_top != self.on_top {
                self.on_top = ui.on_top;
                s.window.set_window_level(if ui.on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            }
        }
        let mut trouble = None;
        if ui.start_with_windows != self.autostart {
            self.autostart = ui.start_with_windows;
            trouble = system::start_with_windows(self.autostart).err();
        }
        let animations = ui.animations;
        if ui.priority != self.priority {
            self.priority = ui.priority;
            set_priority(ui.priority);
        }
        if let Some(s) = self.shell.as_ref().filter(|_| ui.hide_from_capture != self.hidden) {
            self.hidden = ui.hide_from_capture;
            let how = if self.hidden { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            unsafe {
                let _ = SetWindowDisplayAffinity(HWND(s.hwnd as _), how);
            }
        }
        if let Some(e) = trouble {
            self.studio.toast(Tone::Bad, format!("Windows did not accept that: {}", e.message()), None);
        }
        let now = (self.studio.palette, animations);
        if self.styled == Some(now) {
            return;
        }
        self.styled = Some(now);
        self.styled_theme = self.studio.settings.ui.theme.clone();
        self.ctx.set_global_style(style(&now.0, animations));
        if let Some(s) = &self.shell {
            let bgr = |c: Color32| c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16;
            let set = |key, value: u32| unsafe {
                let _ = DwmSetWindowAttribute(HWND(s.hwnd as _), key, &value as *const u32 as _, 4);
            };
            set(DWMWA_USE_IMMERSIVE_DARK_MODE, now.0.dark as u32);
            set(DWMWA_CAPTION_COLOR, bgr(now.0.bg0));
            set(DWMWA_TEXT_COLOR, bgr(now.0.text));
        }
    }

    fn run_ui(&mut self) -> windows::core::Result<()> {
        self.next_ui = None;
        self.style();
        let animations = self.studio.settings.ui.animations;
        let Some(shell) = &mut self.shell else { return Ok(()) };
        let input = shell.input.take_egui_input(&shell.window);
        let studio = &mut self.studio;
        let mut output = self.ctx.run_ui(input, |ui| layout(ui, studio));
        shell.input.handle_platform_output(&shell.window, output.platform_output);
        let place = (studio.settings.ui.theme.clone(), studio.page, studio.section);
        if self.shown.as_ref() != Some(&place) {
            // Before anything of the old picture is replaced. A theme picked in this very layout is
            // drawn in the next one, so it is still the old picture then.
            if place.0 == self.styled_theme && animations && self.shown.is_some() {
                shell.renderer.keep(&studio.shared, &self.levels, studio.palette.bg0)?;
                self.fading = Some(Instant::now());
            }
            if place.0 == self.styled_theme {
                self.shown = Some(place);
            }
        }
        // egui insists that deltas are cleared explicitly, even when applying one fails.
        let mut deltas = std::mem::take(&mut output.textures_delta);
        let mut result = Ok(());
        for (id, list) in &deltas.set {
            for d in list {
                result = result.and_then(|_| shell.renderer.set_texture(*id, d));
            }
        }
        let freed: Vec<_> = deltas.free.iter().copied().collect();
        deltas.clear();
        result?;
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        shell.renderer.set_geometry(primitives, output.pixels_per_point)?;
        for id in freed {
            shell.renderer.free_texture(id);
        }
        let delay = output.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        self.next_ui = Instant::now().checked_add(delay).filter(|_| delay < Duration::from_secs(3600));
        self.sync_to_engine();
        Ok(())
    }

    fn update_meters(&mut self) {
        let dt = self.last_draw.elapsed().as_secs_f32().min(0.25);
        self.last_draw = Instant::now();
        let shared = &self.studio.shared;
        let mut moving = false;
        // Shares of the 60 dB scale per second.
        let fall = match self.studio.settings.audio.meter_decay {
            Decay::Fast => 0.75,
            Decay::Medium => 0.35,
            Decay::Slow => 0.15,
        };
        for (i, k) in shared.channels.iter().enumerate() {
            let db = 20.0 * k.take_peak().max(1e-6).log10();
            let now = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            let l = &mut self.levels[i];
            l.level = now.max(l.level - dt * fall);
            self.peak_age[i] += dt;
            if now >= l.peak {
                (l.peak, self.peak_age[i]) = (now, 0.0);
            } else if self.peak_age[i] > 1.2 {
                l.peak = (l.peak - dt * 0.9).max(l.level);
            }
            moving |= l.level > 0.0 || l.peak > 0.0;
        }
        // Lets the bars fall after sound stops, when nothing else asks for a redraw.
        self.next_live = (moving && self.preview.is_some()).then(|| Instant::now() + Duration::from_millis(33));
        if self.fading.is_some() {
            self.next_live = Some(Instant::now());
        }
    }

    fn draw(&mut self) {
        if self.minimized {
            return;
        }
        self.update_meters();
        let mut result = Ok(());
        if self.next_ui.is_some_and(|t| t <= Instant::now()) {
            result = self.run_ui();
        }
        let clear = self.studio.palette.bg0;
        if let Some(s) = &mut self.shell {
            let t = self.fading.map_or(1.0, |since| since.elapsed().as_secs_f32() / 0.26);
            if t >= 1.0 {
                self.fading = None;
            }
            s.renderer.fade((1.0 - t.min(1.0)).powi(2));
            result = result.and_then(|_| s.renderer.draw(&self.studio.shared, &self.levels, clear));
            if result.is_ok() && s.window.is_visible() == Some(false) {
                s.window.set_visible(true);
                if std::mem::take(&mut self.fill_screen) {
                    s.window.set_maximized(true);
                }
            }
        }
        if result.is_err() && unsafe { self.gpu.device.GetDeviceRemovedReason() }.is_err() {
            // The driver was updated or crashed. A fresh process is the reliable way back.
            self.save();
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg("--restarted").spawn();
            }
            std::process::exit(1);
        }
    }

    /// Gives memory back while nobody looks at the window. What is still needed comes back by itself.
    fn rest(&mut self) {
        if let Some(s) = &mut self.shell {
            let _ = s.renderer.resize((8, 8));
        }
        unsafe {
            if let Ok(d) = self.gpu.device.cast::<IDXGIDevice3>() {
                d.Trim();
            }
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }

    /// Whether a fullscreen game hides our window.
    fn is_covered(&self) -> bool {
        let Some(shell) = self.shell.as_ref().filter(|_| self.studio.settings.ui.pause_preview_in_game) else {
            return false;
        };
        list::fullscreen_window().is_some_and(|game| unsafe {
            MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST)
                == MonitorFromWindow(HWND(shell.hwnd as _), MONITOR_DEFAULTTONEAREST)
        })
    }
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.shell.is_none() {
            match self.create(event_loop) {
                Ok(s) => {
                    self.shell = Some(s);
                    self.update_preview();
                    self.draw();
                    look_for_updates(&mut self.studio, false);
                    let asked = |flag: &str| std::env::args().any(|a| a == flag);
                    let quiet = self.studio.settings.ui.start_minimized && !asked("--restarted");
                    if asked("--minimized") || quiet {
                        self.shell.as_ref().unwrap().window.set_minimized(true);
                    }
                }
                Err(e) => {
                    crate::report(&format!("The window could not be created: {e}"));
                    event_loop.exit();
                }
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Wake) {
        match event {
            Wake::Engine => self.sync_from_engine(),
            Wake::Interface => self.request_ui(),
            Wake::Hotkey(a, down) => {
                // Must work while minimized, when no layout runs.
                self.studio.stats = self.studio.shared.stats.lock().clone();
                self.studio.act(a, down);
                self.sync_to_engine();
                self.request_ui();
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            let now = Instant::now();
            if self.next_ui.is_some_and(|t| t <= now) || self.next_live.is_some_and(|t| t <= now) {
                self.redraw();
            }
            if self.studio.countdown.is_some_and(|t| t <= now) {
                // Must work while minimized, when no layout runs.
                self.studio.tick();
                self.sync_to_engine();
                self.request_ui();
            }
            if self.save_at.is_some_and(|t| t <= now) {
                self.save();
            }
            if self.rest_at.is_some_and(|t| t <= now) {
                self.rest_at = None;
                self.rest();
            }
            if self.next_look <= now {
                self.next_look = now + Duration::from_millis(700);
                self.covered = self.is_covered();
                self.update_preview();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(shell) = &mut self.shell else { return };
        let response = shell.input.on_window_event(&shell.window, &event);
        match event {
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::CloseRequested => {
                let busy = self.studio.stats.recording || self.studio.stats.stream.is_some();
                if busy && self.studio.settings.ui.confirm_quit {
                    self.studio.confirm_quit = true;
                } else {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                self.minimized = size.width == 0 || size.height == 0;
                self.rest_at = self.minimized.then(|| Instant::now() + Duration::from_secs(2));
                if !self.minimized {
                    let _ = shell.renderer.resize((size.width, size.height));
                }
                self.update_preview();
                self.request_ui();
                // Windows blocks the event loop while dragging the edge, so draw right here.
                self.draw();
            }
            _ => {}
        }
        if response.repaint {
            self.request_ui();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.studio.quit {
            return event_loop.exit();
        }
        let visible = !self.minimized;
        let look = (visible && self.studio.settings.ui.pause_preview_in_game).then_some(self.next_look);
        let timers = [
            self.next_ui.filter(|_| visible),
            self.next_live.filter(|_| visible),
            self.save_at,
            self.rest_at,
            self.studio.countdown,
            look,
        ];
        event_loop.set_control_flow(match timers.into_iter().flatten().min() {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
        let _ = &self.proxy;
    }
}
