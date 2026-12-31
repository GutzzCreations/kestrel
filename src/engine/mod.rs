//! The engine thread: polls sources, composites the canvas and feeds the encoder at an exact pace.

pub mod clock;
pub mod compositor;
mod transition;

use crate::{
    audio::{
        device::{Capture, Controls, Kind},
        mixer::{Input, Mixer},
        monitor::Monitor,
    },
    capture::{self, Source, Status, wgc::current_app_name},
    encode::video::VideoEncoder,
    gpu::Gpu,
    model::{
        AudioSettings, CHANNEL_NAMES, CHANNELS, Layout, ReplaySettings, Scene, Settings, SourceKind, Split, Talk, TrackPlan,
        Transform, TransitionKind, TransitionSettings, VideoSettings,
    },
    mux::mp4::AudioTrack,
    output::{Hub, StreamInfo, naming, recorder::Recorder, replay::ReplayBuffer, screenshot},
    stream::{self, Streamer},
};
use compositor::{Compositor, Converter, Frame, Nv12Target, Output};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Graphics::Direct3D11::ID3D11ShaderResourceView,
    System::{
        Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST},
        WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    },
};

/// Textures cycling between compositor and encoder. More only adds delay when overloaded.
const TARGETS: usize = 6;
/// Sources stay warm this long after leaving the scene, so switching back is instant.
const KEEP_WARM: Duration = Duration::from_secs(8);
/// Recording stops before the drive is completely full, leaving room for the final index.
const MIN_FREE: u64 = 300 * 1024 * 1024;
const SILENCE: i64 = 30 * 10_000_000;

pub enum Command {
    /// The scene on the air changed.
    Scene(Scene),
    /// Another scene goes on the air, with a transition.
    Take(Scene),
    /// A scene being prepared, shown only in the preview.
    Stage(Option<Scene>),
    /// Pages of other scenes that stay loaded once they have been shown.
    Keep(Vec<SourceKind>),
    /// Loads a web page again.
    Reload(SourceKind),
    Settings(Box<Settings>),
    StartRecording,
    StopRecording,
    TogglePause,
    StartStream,
    /// Ends the stream once what is held back has gone out, or at once when asked twice.
    StopStream,
    SaveReplay,
    /// Goes on in a new file.
    Split,
    /// Adds a chapter marker.
    Marker,
    /// Saves the whole canvas, or one item by itself.
    Screenshot(Option<u64>),
    ResetStats,
    /// Preview rate, or `None` while nobody can see it.
    Preview(Option<u32>),
    Shutdown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    RecordingStarted(PathBuf),
    RecordingSaved { path: PathBuf, note: Option<String> },
    /// One finished part of a recording that goes on.
    PartSaved(PathBuf),
    Marked(f64),
    ScreenshotSaved(PathBuf),
    /// A newer version is out, or a check the user asked for found none.
    Update(Option<crate::update::Update>),
    /// An MKV file became this MP4.
    Converted(PathBuf),
    ReplaySaved(PathBuf),
    StreamStarted,
    /// The connection broke and is being restored.
    StreamLost,
    /// Over, with the reason if something went wrong.
    StreamEnded(Option<String>),
    LowDisk(u64),
    SilentMic,
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamStats {
    pub status: stream::Status,
    pub stopping: bool,
    pub seconds: f64,
    /// What went out in the last second, and what the encoder aims for.
    pub kbps: u32,
    pub target_kbps: u32,
    pub frames: u64,
    pub dropped: u64,
    pub behind_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub stream: Option<StreamStats>,
    pub recording: bool,
    pub paused: bool,
    /// Length and size of the whole recording, over all its files.
    pub seconds: f64,
    pub bytes: u64,
    /// Files the recording is split into so far.
    pub parts: u32,
    pub replay_seconds: f64,
    pub replay_bytes: usize,
    pub frames: u64,
    /// Frames the encoder had no room for.
    pub dropped: u64,
    /// Frames repeated because compositing ran late.
    pub late: u64,
    pub free_space: Option<u64>,
}

pub struct Canvas {
    pub view: ID3D11ShaderResourceView,
    pub size: (u32, u32),
}

/// State the UI reads directly.
pub struct Shared {
    pub canvas: Mutex<Option<Canvas>>,
    /// The scene being prepared in studio mode.
    pub stage: Mutex<Option<Canvas>>,
    /// Goes up whenever the canvas is redrawn.
    pub canvas_version: AtomicU64,
    /// Goes up whenever `items` or `stats` change in a way the user would see.
    pub info_version: AtomicU64,
    /// Source size and status by item id.
    pub items: Mutex<HashMap<u64, (Option<(f32, f32)>, Status)>>,
    pub stats: Mutex<Stats>,
    pub events: Mutex<Vec<Event>>,
    /// In the order of `CHANNEL_NAMES`.
    pub channels: [Arc<Controls>; CHANNELS],
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn emit(&self, e: Event) {
        self.events.lock().push(e);
        (self.wake)();
    }
}

pub struct Engine {
    tx: Sender<Command>,
    pub shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Engine {
    /// `wake` is called from other threads whenever there is something new to show.
    pub fn start(gpu: &Gpu, settings: Settings, scene: Scene, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            canvas: Mutex::new(None),
            stage: Mutex::new(None),
            canvas_version: AtomicU64::new(0),
            info_version: AtomicU64::new(0),
            items: Mutex::new(HashMap::new()),
            stats: Mutex::new(Stats::default()),
            events: Mutex::new(Vec::new()),
            channels: std::array::from_fn(|i| Arc::new(Controls::new(&settings.audio.channels[i]))),
            wake: Box::new(wake),
        });
        let (tx, rx) = channel();
        let (gpu, s) = (gpu.clone(), shared.clone());
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                unsafe {
                    let _ = RoInitialize(RO_INIT_MULTITHREADED);
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                }
                match Worker::new(gpu, settings, scene, s.clone(), rx) {
                    Ok(mut w) => w.run(),
                    Err(e) => s.emit(Event::Error(format!("Graphics could not start: {}", e.message()))),
                }
            })
            .expect("spawn engine thread");
        Self { tx, shared, thread: Some(thread) }
    }

    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Engine {
    /// Finishes any recording before returning.
    fn drop(&mut self) {
        self.send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct OpenSource {
    kind: SourceKind,
    source: Box<dyn Source>,
    last_used: Instant,
}

/// Encoder and audio, alive while recording or buffering.
struct Session {
    // Dropped in this order: audio first, then the encoder drains into the hub.
    _mixer: Option<Mixer>,
    encoder: VideoEncoder,
    hub: Arc<Hub>,
    info: StreamInfo,
    converter: Converter,
    /// The canvas changed since the last frame was made from it.
    stale: bool,
    base: i64,
    next_frame: u64,
    /// The next submitted frame must be a keyframe.
    want_key: bool,
    targets: Vec<Arc<Nv12Target>>,
    last: Option<Arc<Nv12Target>>,
    /// Session settings are frozen; changes wait for the next session.
    settings: Settings,
}

impl Session {
    /// Requests a keyframe and returns the time of the frame that will carry it.
    fn cut_here(&mut self) -> i64 {
        self.want_key = true;
        self.due()
    }

    fn due(&self) -> i64 {
        self.base + self.info.video.fps.frame_time(self.next_frame)
    }
}

impl Session {
    /// Submits every frame that is due. Returns how many there were, how many of them the encoder
    /// had no room for, and how many repeat a picture because drawing ran late.
    fn encode(&mut self, now: i64, canvas: &ID3D11ShaderResourceView) -> (u64, u64, u64) {
        let (mut frames, mut dropped, mut late) = (0, 0, 0);
        if self.due() > now {
            return (0, 0, 0);
        }
        let mut current = true;
        if self.stale || self.last.is_none() {
            // A target is free once the encoder and `last` have both let go of it.
            match self.targets.iter().find(|t| Arc::strong_count(t) == 1) {
                Some(t) => {
                    current = self.converter.convert(canvas, t).is_ok();
                    self.last = Some(t.clone());
                    self.stale = false;
                }
                None => current = false,
            }
        }
        let fps = self.info.video.fps;
        while self.due() <= now {
            let pts = self.due();
            let duration = fps.frame_time(self.next_frame + 1) - fps.frame_time(self.next_frame);
            self.next_frame += 1;
            late += (frames > 0) as u64;
            frames += 1;
            // After sleep or a long stall, skip ahead instead of encoding seconds of repeats.
            let too_old = now - pts > 5_000_000;
            match &self.last {
                Some(t) if current && !too_old && self.encoder.in_flight() < TARGETS * 2 + self.encoder.delay() => {
                    self.encoder.submit(t.clone(), pts, duration, std::mem::take(&mut self.want_key));
                }
                _ => dropped += 1,
            }
        }
        (frames, dropped, late)
    }
}

/// A stream on the air, with an encoder of its own.
struct Live {
    session: Session,
    streamer: Arc<Streamer>,
    started: Option<i64>,
    kbps: u32,
    /// Bytes sent at some moments of the last second.
    sent: std::collections::VecDeque<(i64, u64)>,
    lost: bool,
    /// A recording was started along with it.
    recording: bool,
}

/// How bright white is, if the canvas has to go above it.
fn white(v: &VideoSettings) -> Option<f32> {
    v.color_space.hdr().then_some(v.hdr_white as f32)
}

/// A change of scenes in progress.
struct Change {
    /// The scene that leaves, or nothing if a frozen picture has to do.
    from: Option<Scene>,
    /// Canvases for the old and the new scene. A cut needs none.
    pictures: Option<(Compositor, Compositor)>,
    asked: i64,
    /// Set once the new scene has something to show.
    began: Option<i64>,
    look: TransitionSettings,
}

struct Active {
    path: PathBuf,
    paused: bool,
    stopping: bool,
    started: i64,
    warned_silent: bool,
    warned_disk: bool,
    note: Arc<Mutex<Option<String>>>,
    /// Length in 100 ns units and size of the files already finished.
    before: (i64, u64),
    parts: u32,
    /// A new file could not be opened, so stay with this one.
    split_failed: bool,
}

type MonitorSetup = (Option<String>, bool, Vec<usize>);

struct Worker {
    gpu: Gpu,
    settings: Settings,
    scene: Scene,
    change: Option<Change>,
    /// The scene being prepared, its canvas, and whether that needs drawing.
    staged: Option<Scene>,
    keep: Vec<SourceKind>,
    stage: Option<Compositor>,
    stage_dirty: bool,
    shared: Arc<Shared>,
    rx: Receiver<Command>,
    compositor: Compositor,
    sources: Vec<OpenSource>,
    /// Open captures with the device each was asked for.
    captures: [Option<(Option<String>, Capture)>; CHANNELS],
    /// Playback of channels to the user, with the setup it was made for.
    monitor: Option<(MonitorSetup, Monitor)>,
    session: Option<Session>,
    live: Option<Live>,
    active: Option<Active>,
    preview: Option<u32>,
    dirty: bool,
    /// The canvas changed since the preview was last told.
    unseen: bool,
    mic_heard: i64,
    stats: Stats,
}

impl Worker {
    fn new(
        gpu: Gpu,
        settings: Settings,
        scene: Scene,
        shared: Arc<Shared>,
        rx: Receiver<Command>,
    ) -> windows::core::Result<Self> {
        let compositor = Compositor::new(&gpu, settings.video.canvas_size(), white(&settings.video))?;
        let mut w = Self {
            gpu,
            settings,
            scene,
            change: None,
            staged: None,
            keep: Vec::new(),
            stage: None,
            stage_dirty: false,
            shared,
            rx,
            compositor,
            sources: Vec::new(),
            captures: Default::default(),
            monitor: None,
            session: None,
            live: None,
            active: None,
            preview: None,
            dirty: true,
            unseen: true,
            mic_heard: 0,
            stats: Stats::default(),
        };
        w.apply_audio();
        w.publish_canvas();
        Ok(w)
    }

    fn publish_canvas(&mut self) {
        *self.shared.canvas.lock() =
            Some(Canvas { view: self.compositor.canvas_srv.clone(), size: self.compositor.size });
    }

    fn run(&mut self) {
        let sleeper = clock::Sleeper::new();
        let mut next_preview = clock::now();
        let mut next_check = Instant::now();
        self.sync_session();
        loop {
            // Commands first. With nothing to draw, sleep until one arrives.
            loop {
                let idle = self.session.is_none() && self.live.is_none() && self.preview.is_none();
                let next = if idle {
                    self.go_idle();
                    self.rx.recv_timeout(Duration::from_secs(3600)).map_err(|e| match e {
                        RecvTimeoutError::Timeout => TryRecvError::Empty,
                        RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
                    })
                } else {
                    self.rx.try_recv()
                };
                match next {
                    Ok(Command::Shutdown) | Err(TryRecvError::Disconnected) => return self.shut_down(),
                    Ok(c) => self.command(c),
                    Err(TryRecvError::Empty) if idle => {}
                    Err(TryRecvError::Empty) => break,
                }
            }
            self.sync_audio();

            let due = self.sessions().map(|s| s.due()).min();
            sleeper.until(due.unwrap_or(next_preview));
            let now = clock::now();
            let changed = self.refresh(now);
            self.encode(now, changed);
            self.unseen |= changed;
            let step = 10_000_000 / self.preview.unwrap_or(60).max(1) as i64;
            if now >= next_preview - step / 8 {
                next_preview = (next_preview + step).max(now - step);
                self.unseen |= self.draw_stage();
                // Sound moves the meters even when the picture stands still.
                let sound = self.shared.channels.iter().any(|c| c.peak() > 0.001);
                if self.preview.is_some() && (std::mem::take(&mut self.unseen) || sound) {
                    self.shared.canvas_version.fetch_add(1, Relaxed);
                    (self.shared.wake)();
                }
            }
            if next_check.elapsed() >= Duration::from_millis(100) {
                next_check = Instant::now();
                self.housekeeping();
            }
        }
    }

    fn sessions(&mut self) -> impl Iterator<Item = &mut Session> {
        self.session.iter_mut().chain(self.live.iter_mut().map(|l| &mut l.session))
    }

    fn command(&mut self, c: Command) {
        match c {
            Command::Scene(s) => {
                if s != self.scene {
                    self.scene = s;
                    self.dirty = true;
                }
            }
            Command::Take(s) => self.take(s),
            Command::Keep(k) => self.keep = k,
            Command::Reload(k) => {
                self.sources.retain(|s| s.kind != k);
                (self.dirty, self.stage_dirty) = (true, true);
            }
            Command::Stage(s) => {
                self.staged = s;
                self.stage_dirty = true;
                if self.staged.is_none() {
                    self.stage = None;
                    *self.shared.stage.lock() = None;
                }
            }
            Command::Settings(s) => {
                self.settings = *s;
                self.apply_audio();
                self.sync_session();
            }
            Command::StartRecording => self.start_recording(),
            Command::StopRecording => self.stop_recording(None),
            Command::TogglePause => self.toggle_pause(),
            Command::StartStream => self.start_stream(),
            Command::StopStream => {
                if let Some(l) = &self.live {
                    l.streamer.stop(false);
                }
            }
            Command::SaveReplay => self.save_replay(),
            Command::Split => self.split(),
            Command::Marker => self.mark(),
            Command::Screenshot(item) => self.screenshot(item),
            Command::ResetStats => (self.stats.frames, self.stats.dropped, self.stats.late) = (0, 0, 0),
            Command::Preview(p) => {
                self.dirty |= p.is_some() && self.preview.is_none();
                self.stage_dirty |= p.is_some();
                self.preview = p;
            }
            Command::Shutdown => {}
        }
    }

    /// Releases every capture while there is nothing to show or record.
    fn go_idle(&mut self) {
        self.sources.clear();
        self.monitor = None;
        self.captures = Default::default();
        self.change = None;
        self.dirty = true;
    }

    fn apply_audio(&mut self) {
        let a = &self.settings.audio;
        for (controls, c) in self.shared.channels.iter().zip(&a.channels) {
            controls.apply(c);
            controls.true_peak.store(a.true_peak, Relaxed);
        }
    }

    fn sync_audio(&mut self) {
        // A running session keeps the devices it started with.
        let running = self.session.as_ref().or(self.live.as_ref().map(|l| &l.session));
        let a = running.map_or(&self.settings.audio, |s| &s.settings.audio);
        let mut changed = false;
        for (i, slot) in self.captures.iter_mut().enumerate() {
            let c = &a.channels[i];
            let current = slot.as_ref().map(|(device, _)| device);
            if current != c.enabled.then_some(&c.device) {
                changed = true;
                *slot = None;
                if c.enabled {
                    let kind = if CHANNEL_NAMES[i].1 { Kind::Mic } else { Kind::Desktop };
                    let controls = self.shared.channels[i].clone();
                    *slot = Some((c.device.clone(), Capture::start(kind, c.device.clone(), controls)));
                }
            }
        }
        // Monitoring never touches the recording, so it follows the settings right away.
        let now = &self.settings.audio;
        let heard = (0..CHANNELS).filter(|i| now.channels[*i].monitor && self.captures[*i].is_some());
        let want = (now.monitor_device.clone(), now.no_ducking, heard.collect::<Vec<_>>());
        if changed || self.monitor.as_ref().map(|m| &m.0) != (!want.2.is_empty()).then_some(&want) {
            self.monitor = None;
            if !want.2.is_empty() {
                let inputs = self.inputs().into_iter().filter(|i| want.2.contains(&i.channel)).collect();
                self.monitor = Some((want.clone(), Monitor::start(want.0, inputs, want.1)));
            }
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let open = self.captures.iter().enumerate();
        open.filter_map(|(channel, c)| {
            let (_, c) = c.as_ref()?;
            Some(Input { ring: c.ring.clone(), controls: c.controls.clone(), channel })
        })
        .collect()
    }

    /// The replay buffer can be on just for the length of a stream.
    fn replay_wanted(&self) -> ReplaySettings {
        let with_stream = self.live.is_some() && self.settings.stream.replay_too;
        let r = &self.settings.replay;
        ReplaySettings { enabled: r.enabled || with_stream, ..r.clone() }
    }

    /// Starts, restarts or ends the encoding session to match the settings.
    fn sync_session(&mut self) {
        let replay = self.replay_wanted();
        if self.active.is_some() {
            // Mid-recording, the replay buffer is the one thing that can come and go.
            if let Some(s) = self.session.as_mut().filter(|s| !s.settings.replay.same_buffer(&replay)) {
                let buffer = || ReplayBuffer::new(s.info.clone(), &replay);
                let fresh = replay.enabled.then(buffer);
                *s.hub.replay.lock() = fresh;
                s.settings.replay = replay;
            }
            return;
        }
        let stale = self.session.as_ref().is_some_and(|s| {
            let old = &s.settings;
            old.video != self.settings.video
                || !same_audio(&old.audio, &self.settings.audio)
                || !old.replay.same_buffer(&replay)
        });
        if stale || !replay.enabled {
            self.session = None;
        }
        if self.session.is_none() && self.live.is_none() {
            match self.compositor.resize(self.settings.video.canvas_size(), white(&self.settings.video)) {
                Ok(false) => {}
                Ok(true) => {
                    self.publish_canvas();
                    self.dirty = true;
                }
                Err(e) => self.shared.emit(Event::Error(format!("Canvas could not be resized: {}", e.message()))),
            }
        }
        if replay.enabled && self.session.is_none() {
            if self.start_session()
                && let Some(s) = &self.session
            {
                *s.hub.replay.lock() = Some(ReplayBuffer::new(s.info.clone(), &replay));
            }
        }
    }

    fn start_session(&mut self) -> bool {
        let plan = self.settings.audio.plan();
        self.session = self.open_session(self.settings.video.clone(), plan);
        if self.session.is_some() && self.live.is_none() {
            self.stats = Stats::default();
        }
        self.session.is_some()
    }

    /// Prepares an encoder and a mixer. Problems are reported to the user.
    fn open_session(&mut self, video: VideoSettings, plan: Vec<TrackPlan>) -> Option<Session> {
        self.warm_up();
        self.sync_audio();
        let a = &self.settings.audio;
        let inputs: Vec<_> = if plan.is_empty() { vec![] } else { self.inputs() };
        let track = |t: &TrackPlan| AudioTrack { name: t.name.clone(), bitrate: t.kbps * 1000, rate: a.sample_rate };
        let info = StreamInfo { audio: plan.iter().map(track).collect(), video };
        let hub = Arc::new(Hub::default());
        let h = hub.clone();
        let encoder = match VideoEncoder::start(&self.gpu, &info.video, move |f| h.video(f)) {
            Ok(e) => e,
            Err(e) => {
                self.shared.emit(Event::Error(format!("Your graphics card could not start this video format: {e}")));
                return None;
            }
        };
        if let Some(why) = &encoder.warning {
            let text = format!("Using basic encoder settings, because the detailed ones did not work: {why}");
            self.shared.emit(Event::Error(text));
        }
        let made = Converter::new(&self.gpu, self.compositor.size, self.compositor.hdr.is_some(), Output::from(&info.video)).and_then(|c| {
            let targets = (0..TARGETS + encoder.delay()).map(|_| c.target().map(Arc::new)).collect::<Result<Vec<_>, _>>();
            Ok((targets?, c))
        });
        let (targets, converter) = match made {
            Ok(t) => t,
            Err(e) => {
                self.shared.emit(Event::Error(format!("Not enough video memory: {}", e.message())));
                return None;
            }
        };
        // Frames of the recording and the stream fall on the same moments, so one drawing serves both.
        let base = self.sessions().map(|s| s.due()).next().unwrap_or_else(clock::now);
        let h = hub.clone();
        let (mono, rate) = (self.settings.audio.mono, self.settings.audio.sample_rate);
        let mixer = (!inputs.is_empty())
            .then(|| Mixer::start(inputs, plan, mono, rate, base, clock::now, move |t, d, p| h.audio(t, d, p)));
        self.dirty = true;
        Some(Session {
            _mixer: mixer,
            encoder,
            hub,
            info,
            converter,
            stale: true,
            base,
            next_frame: 0,
            want_key: true,
            targets,
            last: None,
            settings: self.settings.clone(),
        })
    }

    fn start_stream(&mut self) {
        if self.live.is_some() {
            return;
        }
        let s = self.settings.stream.clone();
        let (url, key) = (s.url(), s.key());
        if url.is_empty() || key.trim().is_empty() && s.service != crate::model::Service::Custom {
            return self.shared.emit(Event::StreamEnded(Some("Enter your stream key in Settings first".into())));
        }
        let plan = s.plan(&self.settings.audio);
        let Some(session) = self.open_session(s.video(&self.settings.video), plan) else {
            return self.shared.emit(Event::StreamEnded(None));
        };
        let kbps = session.info.video.bitrate_kbps();
        let streamer = Arc::new(Streamer::start(stream::Config {
            url,
            key,
            network: s.network,
            video: session.info.video.clone(),
            audio: session.info.audio.first().cloned(),
            delay: s.delay_seconds as i64 * 10_000_000,
            retries: if s.reconnect { s.retries } else { 0 },
            retry_wait: Duration::from_secs(s.retry_seconds as u64),
            adapt: s.adapt,
        }));
        *session.hub.stream.lock() = Some(streamer.clone());
        let recording = s.record_too && self.active.is_none();
        self.live = Some(Live { session, streamer, started: None, kbps, sent: Default::default(), lost: false, recording });
        self.sync_session();
        if recording {
            self.start_recording();
        }
    }

    /// Ten times a second: how the stream is doing.
    fn watch_stream(&mut self, now: i64) {
        let Some(l) = &mut self.live else { return self.stats.stream = None };
        let p = &l.streamer.progress;
        let status = p.status.lock().clone();
        match &status {
            stream::Status::Live => {
                if l.started.is_none() {
                    l.started = Some(now);
                    self.shared.emit(Event::StreamStarted);
                }
                l.lost = false;
            }
            stream::Status::Waiting(..) if !l.lost => {
                l.lost = true;
                self.shared.emit(Event::StreamLost);
            }
            _ => {}
        }
        let wanted = p.kbps.load(Relaxed);
        if wanted > 0 && wanted != l.kbps {
            l.kbps = wanted;
            l.session.encoder.set_bitrate(wanted);
        }
        l.sent.push_back((now, p.bytes.load(Relaxed)));
        while l.sent.len() > 2 && l.sent[1].0 < now - 10_000_000 {
            l.sent.pop_front();
        }
        let ((t0, b0), (t1, b1)) = (l.sent[0], *l.sent.back().unwrap());
        let stats = StreamStats {
            stopping: l.streamer.is_stopping(),
            seconds: l.started.map_or(0.0, |s| (now - s) as f64 / 1e7),
            kbps: if t1 > t0 { ((b1 - b0) as f64 * 80_000.0 / (t1 - t0) as f64) as u32 } else { 0 },
            target_kbps: l.kbps,
            frames: p.sent.load(Relaxed),
            dropped: p.dropped.load(Relaxed),
            behind_ms: p.behind.load(Relaxed),
            status: status.clone(),
        };
        self.stats.stream = Some(stats);
        let failed = l.session.encoder.failed();
        if failed {
            l.streamer.stop(true);
        }
        if let stream::Status::Ended(why) = status {
            let l = self.live.take().unwrap();
            *l.session.hub.stream.lock() = None;
            drop(l.session);
            self.stats.stream = None;
            let why = if failed { Some("The video encoder stopped responding".into()) } else { why };
            self.shared.emit(Event::StreamEnded(why));
            if l.recording && !self.settings.stream.keep_recording {
                self.stop_recording(None);
            }
            self.sync_session();
        }
    }

    /// Coming from idle, gives sources a moment so a recording does not open on a black frame.
    fn warm_up(&mut self) {
        let give_up = Instant::now() + Duration::from_millis(400);
        loop {
            self.dirty |= self.refresh(clock::now());
            let waiting = self.scene.items.iter().filter(|i| i.visible).any(|i| {
                let source = self.sources.iter().find(|s| s.kind == i.kind);
                source.is_none_or(|s| s.source.frame().is_none() && s.source.status() == Status::Starting)
            });
            if !waiting || Instant::now() > give_up {
                return;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn start_recording(&mut self) {
        if self.active.is_some() {
            return;
        }
        let o = self.settings.output.clone();
        let folder = o.folder.clone().unwrap_or_else(naming::default_folder);
        if naming::free_space(&folder).is_some_and(|f| f < MIN_FREE * 2) {
            return self.shared.emit(Event::Error("There is not enough free space to record".into()));
        }
        let path = match self.new_path(naming::Kind::Recording) {
            Ok(p) => p,
            Err(e) => return self.shared.emit(Event::Error(format!("Cannot use {}: {e}", folder.display()))),
        };
        if self.session.is_none() && !self.start_session() {
            return;
        }
        let s = self.session.as_mut().unwrap();
        let from = s.cut_here();
        let note = Arc::new(Mutex::new(None::<String>));
        let now = clock::now();
        let recorder = Recorder::start(path.clone(), o.overwrite, s.info.clone(), from, finisher(self.shared.clone(), note.clone(), path.clone()));
        match recorder {
            Ok(r) => {
                s.hub.recorders.lock().push(r);
                self.mic_heard = now;
                self.active = Some(Active {
                    path: path.clone(),
                    paused: false,
                    stopping: false,
                    started: now,
                    warned_silent: false,
                    warned_disk: false,
                    note,
                    before: (0, 0),
                    parts: 1,
                    split_failed: false,
                });
                self.shared.emit(Event::RecordingStarted(path));
            }
            Err(e) => {
                self.shared.emit(Event::Error(format!("Cannot write to {}: {e}", folder.display())));
                self.sync_session();
            }
        }
    }

    fn stop_recording(&mut self, note: Option<String>) {
        let (Some(a), Some(s)) = (&mut self.active, &self.session) else { return };
        if !a.stopping {
            a.stopping = true;
            *a.note.lock() = note;
            if let Some(r) = s.hub.recorders.lock().last() {
                r.stop(clock::now());
            }
        }
    }

    fn toggle_pause(&mut self) {
        let (Some(a), Some(s)) = (&mut self.active, &mut self.session) else { return };
        if a.stopping {
            return;
        }
        a.paused = !a.paused;
        let now = clock::now();
        let at = if a.paused { now } else { s.cut_here() };
        if let Some(r) = s.hub.recorders.lock().last() {
            if a.paused { r.pause(at) } else { r.resume(at) }
        }
        if !a.paused {
            self.mic_heard = now;
        }
    }

    /// A path for a new file, named after what is going on right now.
    fn new_path(&self, kind: naming::Kind) -> std::io::Result<PathBuf> {
        let app = current_app_name();
        let names = naming::Names { app: app.as_deref(), scene: &self.scene.name, video: &self.settings.video, kind };
        naming::new_path(&self.settings.output, &names, |p| self.is_open(p))
    }

    /// Whether a recording is still being written to this file.
    fn is_open(&self, path: &std::path::Path) -> bool {
        self.session.as_ref().is_some_and(|s| s.hub.recorders.lock().iter().any(|r| r.path == path))
    }

    /// Ends the current file and goes on in a new one, without losing a frame.
    fn split(&mut self) {
        if self.active.as_ref().is_none_or(|a| a.stopping || a.paused) {
            return;
        }
        let path = self.new_path(naming::Kind::Recording);
        let (a, s) = (self.active.as_mut().unwrap(), self.session.as_mut().unwrap());
        let from = s.cut_here();
        let note = Arc::new(Mutex::new(None::<String>));
        let replace = self.settings.output.overwrite;
        let started = path.and_then(|path| {
            let done = finisher(self.shared.clone(), note.clone(), path.clone());
            Recorder::start(path, replace, s.info.clone(), from, done)
        });
        match started {
            Ok(r) => {
                let mut recorders = s.hub.recorders.lock();
                if let Some(old) = recorders.last() {
                    *a.note.lock() = Some(PART.into());
                    a.before.0 += old.progress.duration.load(Relaxed);
                    a.before.1 += old.progress.bytes.load(Relaxed);
                    old.stop(from);
                }
                (a.path, a.note) = (r.path.clone(), note);
                a.parts += 1;
                recorders.push(r);
            }
            Err(e) => {
                a.split_failed = true;
                self.shared.emit(Event::Error(format!("A new file could not be started, so this one goes on: {e}")));
            }
        }
    }

    fn mark(&mut self) {
        let (Some(a), Some(s)) = (&self.active, &self.session) else { return };
        if a.stopping {
            return;
        }
        if let Some(r) = s.hub.recorders.lock().last() {
            r.chapter(clock::now());
            self.shared.emit(Event::Marked(self.stats.seconds));
        }
    }

    fn screenshot(&mut self, item: Option<u64>) {
        // Nothing is being drawn while idle, so bring the canvas up to date first.
        if self.session.is_none() && self.live.is_none() && self.preview.is_none() {
            self.warm_up();
        }
        let shot = match item {
            None => Ok((self.compositor.size, self.compositor.picture(), true)),
            Some(id) => self.picture_of(id).map(|(size, px)| (size, px, false)),
        };
        let path = self.new_path(naming::Kind::Screenshot);
        let shared = self.shared.clone();
        match (shot, path) {
            (Ok((size, Ok(pixels), opaque)), Ok(path)) => {
                std::thread::spawn(move || {
                    shared.emit(match screenshot::save(&path, size, &pixels, opaque) {
                        Ok(()) => Event::ScreenshotSaved(path),
                        Err(e) => Event::Error(format!("Screenshot could not be saved: {}", e.message())),
                    });
                });
            }
            (Err(why), _) => shared.emit(Event::Error(why.into())),
            (_, Err(e)) => shared.emit(Event::Error(format!("Screenshot could not be saved: {e}"))),
            (Ok((_, Err(e), _)), _) => shared.emit(Event::Error(format!("Screenshot failed: {}", e.message()))),
        }
    }

    /// One source by itself, in its own size.
    #[allow(clippy::type_complexity)]
    fn picture_of(&self, id: u64) -> Result<((u32, u32), windows::core::Result<Vec<u8>>), &'static str> {
        let scenes = [self.staged.as_ref(), Some(&self.scene)];
        let item = scenes.into_iter().flatten().flat_map(|s| &s.items).find(|i| i.id == id).ok_or("Select a source first")?;
        let source = self.sources.iter().find(|s| s.kind == item.kind);
        let frame = source.and_then(|s| s.source.frame()).ok_or("This source has no picture right now")?;
        let mut frame = frame.clone();
        if matches!(item.kind, SourceKind::Color { .. }) {
            let canvas = (self.compositor.size.0 as f32, self.compositor.size.1 as f32);
            (frame.size, frame.texture_size) = (canvas, canvas);
        }
        let t = Transform { opacity: 1.0, flip_h: false, flip_v: false, x: 0.0, y: 0.0, ..item.transform };
        let t = if item.layout == Layout::Free { t } else { Transform::default() };
        let (w, h) = (frame.size.0 - t.crop_l - t.crop_r, frame.size.1 - t.crop_t - t.crop_b);
        let size = (w.round().clamp(1.0, 8192.0) as u32, h.round().clamp(1.0, 8192.0) as u32);
        let t = Transform { w: size.0 as f32, h: size.1 as f32, ..t };
        let draw = || {
            let c = Compositor::new(&self.gpu, size, None)?;
            c.draw_on([0.0; 4], std::iter::once((&t, &frame)))?;
            self.gpu.read_back(&c.canvas)
        };
        Ok((size, draw()))
    }

    fn save_replay(&mut self) {
        let clip = self.session.as_ref().and_then(|s| {
            let mut replay = s.hub.replay.lock();
            let replay = replay.as_mut()?;
            let clip = replay.snapshot()?;
            if self.settings.replay.clear_after_save {
                replay.clear();
            }
            Some(clip)
        });
        let Some(clip) = clip else {
            let why = if self.settings.replay.enabled {
                "The replay buffer is still filling up"
            } else {
                "Turn on the replay buffer in Settings first"
            };
            return self.shared.emit(Event::Error(why.into()));
        };
        let path = self.new_path(naming::Kind::Replay(&self.settings.replay));
        let (shared, replace) = (self.shared.clone(), self.settings.output.overwrite);
        std::thread::spawn(move || {
            shared.emit(match path.and_then(|p| clip.save(&p, replace).map(|_| p)) {
                Ok(p) => Event::ReplaySaved(p),
                Err(e) => Event::Error(format!("Replay could not be saved: {e}")),
            });
        });
    }

    /// Polls the scene's sources and redraws the canvas if anything changed.
    fn refresh(&mut self, now: i64) -> bool {
        let moment = Instant::now();
        let fps = self.settings.video.fps.as_f64();
        let mut changed = std::mem::take(&mut self.dirty);
        let uses = |s: &Scene, k: &SourceKind| s.items.iter().any(|i| i.visible && i.kind == *k);
        let leaving = self.change.as_ref().and_then(|c| c.from.as_ref());
        let staged = self.staged.as_ref().filter(|_| self.preview.is_some());
        let scenes = [Some(&self.scene), leaving, staged];
        for item in scenes.iter().flatten().flat_map(|s| &s.items).filter(|i| i.visible) {
            if !self.sources.iter().any(|s| s.kind == item.kind) {
                let source = capture::open(&self.gpu, &item.kind, fps);
                self.sources.push(OpenSource { kind: item.kind.clone(), source, last_used: moment });
            }
        }
        for s in &mut self.sources {
            let used = scenes.map(|x| x.is_some_and(|x| uses(x, &s.kind)));
            if used != [false; 3] {
                s.last_used = moment;
                let news = s.source.poll();
                changed |= news && (used[0] || used[1]);
                self.stage_dirty |= news && used[2];
            }
        }
        // Captures are slow to open, so they stay ready for a while. The rest is cheap to make
        // again, and dragging a text size creates a new one every frame.
        self.sources.retain(|s| {
            let capture = !matches!(s.kind, SourceKind::Text { .. } | SourceKind::Image { .. } | SourceKind::Color { .. });
            s.last_used == moment || self.keep.contains(&s.kind) || capture && moment - s.last_used < KEEP_WARM
        });
        if self.change.is_some() {
            return self.advance(now, changed);
        }
        if changed {
            self.draw_scene(&self.scene, &self.compositor);
        }
        changed
    }

    fn draw_scene(&self, scene: &Scene, on: &Compositor) {
        let canvas = (on.size.0 as f32, on.size.1 as f32);
        let placed: Vec<(Transform, Frame)> = scene
            .items
            .iter()
            .filter(|i| i.visible)
            .filter_map(|i| {
                let f = self.sources.iter().find(|s| s.kind == i.kind)?.source.frame()?;
                // A solid color has no shape of its own, so it fills the canvas.
                let mut f = f.clone();
                if matches!(i.kind, SourceKind::Color { .. }) {
                    (f.size, f.texture_size) = (canvas, canvas);
                }
                Some((i.placement(f.size, canvas), f))
            })
            .collect();
        let _ = on.draw(placed.iter().map(|(t, f)| (t, f)));
    }

    /// Puts another scene on the air.
    fn take(&mut self, scene: Scene) {
        let look = self.settings.transition.clone();
        // A change that is interrupted goes on from the picture it had reached.
        let halfway = self.change.take().is_some_and(|c| c.began.is_some());
        let from = std::mem::replace(&mut self.scene, scene);
        self.dirty = true;
        if self.session.is_none() && self.live.is_none() && self.preview.is_none() {
            return;
        }
        let picture = || Compositor::new(&self.gpu, self.compositor.size, self.compositor.hdr);
        let pictures = match look.kind {
            TransitionKind::Cut => None,
            _ => picture().and_then(|a| Ok((a, picture()?))).ok(),
        };
        if let Some((old, _)) = &pictures {
            old.copy(&self.compositor);
        }
        let from = (!halfway).then_some(from);
        self.change = Some(Change { from, pictures, asked: clock::now(), began: None, look });
    }

    /// Draws a change of scenes. Returns whether the canvas is different now.
    fn advance(&mut self, now: i64, changed: bool) -> bool {
        let Some(mut c) = self.change.take() else { return changed };
        if c.began.is_none() {
            // Captures take a moment to deliver their first picture. Nobody should see that.
            let ready = self.scene.items.iter().filter(|i| i.visible).all(|i| {
                let s = self.sources.iter().find(|s| s.kind == i.kind);
                s.is_some_and(|s| s.source.frame().is_some() || matches!(s.source.status(), Status::Waiting(_)))
            });
            if ready || now - c.asked > 3_000_000 {
                c.began = Some(now);
            }
        }
        let (Some(began), Some((old, new))) = (c.began, &c.pictures) else {
            if c.began.is_some() {
                self.draw_scene(&self.scene, &self.compositor);
                return true;
            }
            if let Some(from) = c.from.as_ref().filter(|_| changed) {
                self.draw_scene(from, &self.compositor);
            }
            self.change = Some(c);
            return changed;
        };
        let t = (now - began) as f32 / (c.look.ms as f32 * 10_000.0);
        if t >= 1.0 {
            self.draw_scene(&self.scene, &self.compositor);
            return true;
        }
        if let Some(from) = &c.from {
            self.draw_scene(from, old);
        }
        self.draw_scene(&self.scene, new);
        let _ = self.compositor.mix(&transition::layers(c.look.kind, c.look.direction, t), old, new);
        self.change = Some(c);
        true
    }

    /// Redraws the scene being prepared, if someone is looking.
    fn draw_stage(&mut self) -> bool {
        let Some(scene) = self.staged.as_ref().filter(|_| self.preview.is_some() && self.stage_dirty) else {
            return false;
        };
        let size = self.compositor.size;
        let hdr = self.compositor.hdr;
        if self.stage.as_ref().is_none_or(|s| (s.size, s.hdr) != (size, hdr)) {
            let Ok(new) = Compositor::new(&self.gpu, size, hdr) else { return false };
            *self.shared.stage.lock() = Some(Canvas { view: new.canvas_srv.clone(), size });
            self.stage = Some(new);
        }
        self.draw_scene(scene, self.stage.as_ref().unwrap());
        self.stage_dirty = false;
        true
    }

    /// Submits every frame that is due. A picture that did not change is sent again as it is,
    /// which costs no compositing or conversion.
    fn encode(&mut self, now: i64, changed: bool) {
        if let Some(l) = &mut self.live {
            l.session.want_key |= l.streamer.progress.want_key.swap(false, Relaxed);
        }
        if let Some(s) = &mut self.session {
            s.want_key |= s.hub.replay.lock().as_mut().is_some_and(|r| r.wants_key());
        }
        let canvas = self.compositor.canvas_srv.clone();
        let main = self.session.is_some();
        let (mut frames, mut dropped, mut late) = (0, 0, 0);
        for (i, s) in self.sessions().enumerate() {
            s.stale |= changed;
            let counted = s.encode(now, &canvas);
            // Shows the numbers of the recording, or of the stream when it is alone.
            if i == 0 || !main {
                (frames, dropped, late) = counted;
            }
        }
        self.stats.frames += frames;
        self.stats.dropped += dropped;
        self.stats.late += late;
    }

    /// Ten times a second: statistics, warnings, and finishing up.
    fn housekeeping(&mut self) {
        let now = clock::now();
        let mics = || (0..CHANNELS).filter(|i| CHANNEL_NAMES[*i].1);
        if mics().fold(false, |any, i| self.shared.channels[i].heard() || any) {
            self.mic_heard = now;
        }
        self.watch_stream(now);
        let mut stop_note = None;
        let (mut finished, mut full) = (false, false);
        if let (Some(a), Some(s)) = (&mut self.active, &self.session) {
            let mut recorders = s.hub.recorders.lock();
            let p = recorders.last().unwrap().progress.clone();
            let (length, size) = (p.duration.load(Relaxed), p.bytes.load(Relaxed));
            self.stats.seconds = (a.before.0 + length) as f64 / 1e7;
            self.stats.bytes = a.before.1 + size;
            self.stats.parts = a.parts;
            finished = p.done.load(Relaxed);
            recorders.retain(|r| !r.progress.done.load(Relaxed));
            drop(recorders);
            let o = &self.settings.output;
            full = !a.split_failed
                && match o.split {
                    Split::Off => false,
                    Split::Time => length >= o.split_minutes as i64 * 600_000_000,
                    Split::Size => size >= (o.split_mb as u64) << 20,
                };
            if s.encoder.failed() {
                stop_note = Some("The video encoder stopped responding".to_string());
            }
            // Checking a drive can spin it up, so do it every few seconds only.
            if self.stats.free_space.is_none() || (now / 1_000_000) % 50 == 0 {
                self.stats.free_space = naming::free_space(&a.path);
            }
            if let Some(free) = self.stats.free_space {
                if free < MIN_FREE {
                    stop_note = Some("The drive is full".to_string());
                } else if !a.warned_disk && free < (self.settings.output.low_disk_gb as u64) << 30 {
                    a.warned_disk = true;
                    self.shared.emit(Event::LowDisk(free));
                }
            }
            let listening = self.settings.ui.silent_mic_alert
                && !a.paused
                && mics().any(|i| {
                    let c = &self.settings.audio.channels[i];
                    s.settings.audio.channels[i].enabled && !c.muted && c.talk == Talk::Always
                });
            if listening && !a.warned_silent && now - self.mic_heard > SILENCE && now - a.started > SILENCE {
                a.warned_silent = true;
                self.shared.emit(Event::SilentMic);
            }
        }
        if stop_note.is_some() {
            self.stop_recording(stop_note);
        } else if full && !finished {
            self.split();
        }
        if finished {
            self.active = None;
            self.stats.parts = 0;
            self.stats.seconds = 0.0;
            self.stats.bytes = 0;
            self.stats.free_space = None;
            self.sync_session();
        }
        if self.active.is_none() && self.session.as_ref().is_some_and(|s| s.encoder.failed()) {
            self.session = None;
            self.settings.replay.enabled = false;
            self.shared.emit(Event::Error("The video encoder stopped, so the replay buffer is off".into()));
        }
        let replay = self.session.as_ref().and_then(|s| {
            s.hub.replay.lock().as_ref().map(|r| (r.duration() as f64 / 1e7, r.bytes()))
        });
        (self.stats.replay_seconds, self.stats.replay_bytes) = replay.unwrap_or_default();
        self.stats.recording = self.active.as_ref().is_some_and(|a| !a.stopping);
        self.stats.paused = self.active.as_ref().is_some_and(|a| a.paused);
        let items: HashMap<_, _> = self
            .scene
            .items
            .iter()
            .chain(self.staged.iter().flat_map(|s| &s.items))
            .filter_map(|i| {
                let s = self.sources.iter().find(|s| s.kind == i.kind)?;
                Some((i.id, (s.source.frame().map(|f| f.size), s.source.status())))
            })
            .collect();
        // Only what the user would see counts as news.
        let shown = |s: &Stats| {
            let stream = s.stream.clone().map(|t| StreamStats { frames: 0, seconds: t.seconds.floor(), kbps: 0, behind_ms: 0, ..t });
            Stats { frames: 0, seconds: (s.seconds * 10.0).floor(), stream, ..s.clone() }
        };
        let mut stats = self.shared.stats.lock();
        let mut old_items = self.shared.items.lock();
        let news = shown(&stats) != shown(&self.stats) || *old_items != items;
        *stats = self.stats.clone();
        *old_items = items;
        drop((stats, old_items));
        if news {
            self.shared.info_version.fetch_add(1, Relaxed);
            if self.preview.is_some() {
                (self.shared.wake)();
            }
        }
    }

    fn shut_down(&mut self) {
        self.stop_recording(None);
        let begun = Instant::now();
        if let Some(l) = &self.live {
            l.streamer.stop(self.settings.stream.delay_seconds > 0);
        }
        let busy = |w: &Self| w.active.is_some() && begun.elapsed().as_secs() < 5 || w.live.is_some() && begun.elapsed().as_secs() < 2;
        while busy(self) {
            if self.session.is_some() {
                let changed = self.refresh(clock::now());
                self.encode(clock::now(), changed);
            }
            self.housekeeping();
            std::thread::sleep(Duration::from_millis(5));
        }
        self.live = None;
        self.session = None;
        self.go_idle();
    }
}

/// Whether two audio setups produce the same tracks. Volume and mute apply live.
fn same_audio(a: &AudioSettings, b: &AudioSettings) -> bool {
    let devices = |a: &AudioSettings| a.channels.each_ref().map(|c| (c.enabled, c.device.clone()));
    a.mono == b.mono && a.sample_rate == b.sample_rate && a.plan() == b.plan() && devices(a) == devices(b)
}

/// Marks a file as one part of a longer recording.
const PART: &str = "part";

/// Reports how a file turned out, once the recorder is done with it.
fn finisher(
    shared: Arc<Shared>,
    note: Arc<Mutex<Option<String>>>,
    path: PathBuf,
) -> impl FnOnce(std::io::Result<()>) + Send + 'static {
    move |result| {
        let note = note.lock().take();
        shared.emit(match result {
            Ok(()) if note.as_deref() == Some(PART) => Event::PartSaved(path),
            Ok(()) => Event::RecordingSaved { path, note },
            Err(e) => Event::Error(format!("Recording stopped early: {e}. Saved up to that point: {}", path.display())),
        });
    }
}
