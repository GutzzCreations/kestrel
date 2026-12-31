//! Everything the user can configure: settings, scenes and the items in them.
//!
//! Every struct uses `#[serde(default)]` so files from older or newer versions still load.

use crate::{audio::aac::BITRATES, stream::rtmp::Network};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;
pub const MAX_FPS: u32 = 120;

/// Output sizes offered in Settings.
pub const RESOLUTIONS: &[(u32, u32, &str)] = &[
    (1280, 720, "720p"),
    (1600, 900, "900p"),
    (1920, 1080, "1080p"),
    (2560, 1440, "1440p"),
    (3840, 2160, "4K"),
];

/// Frame rate as an exact fraction, so 59.94 stays 60000/1001.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fps {
    pub num: u32,
    pub den: u32,
}

impl Fps {
    pub const fn new(num: u32, den: u32) -> Self {
        Self { num, den }
    }
    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
    /// Start time of frame `n` in 100 ns units, computed without accumulating error.
    pub fn frame_time(self, n: u64) -> i64 {
        (n as u128 * 10_000_000 * self.den as u128 / self.num as u128) as i64
    }
    pub fn label(self) -> String {
        if self.den == 1 {
            format!("{}", self.num)
        } else {
            format!("{:.2}", self.as_f64())
        }
    }
    fn sanitized(self) -> Self {
        if self.num == 0 || self.den == 0 || self.as_f64() < 1.0 || self.as_f64() > MAX_FPS as f64 {
            Self::default()
        } else {
            self
        }
    }
}

impl Default for Fps {
    fn default() -> Self {
        Self::new(60, 1)
    }
}

pub const FRAME_RATES: &[Fps] = &[
    Fps::new(24, 1),
    Fps::new(25, 1),
    Fps::new(30_000, 1001),
    Fps::new(30, 1),
    Fps::new(48, 1),
    Fps::new(50, 1),
    Fps::new(60_000, 1001),
    Fps::new(60, 1),
    Fps::new(75, 1),
    Fps::new(90, 1),
    Fps::new(100, 1),
    Fps::new(120, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Codec {
    #[default]
    H264,
    Hevc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quality {
    Compact,
    #[default]
    Balanced,
    High,
    /// Uses `VideoSettings::custom_kbps`.
    Custom,
}

/// How a custom quality spends its bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Rate {
    /// Always the same bitrate.
    Constant,
    /// An average, with room for busy moments.
    #[default]
    Variable,
    /// The same quality for every frame, whatever it costs.
    Fixed,
    /// Aims for a quality but never goes over a limit.
    Target,
    Lossless,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Tuning {
    #[default]
    Quality,
    LowLatency,
    UltraLowLatency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Multipass {
    Off,
    #[default]
    Quarter,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Profile {
    #[default]
    High,
    Main,
    Baseline,
}

/// How the canvas is shrunk when the recording is smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Filter {
    Bilinear,
    Area,
    #[default]
    Bicubic,
    Lanczos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorSpace {
    #[default]
    Rec709,
    Rec601,
    /// Rec. 2100 with the PQ curve, known as HDR10.
    Pq,
    /// Rec. 2100 with the curve made for broadcasts.
    Hlg,
}

impl ColorSpace {
    pub fn hdr(self) -> bool {
        matches!(self, Self::Pq | Self::Hlg)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    /// Size of the recording.
    pub width: u32,
    pub height: u32,
    /// Size of the canvas, or zero for the size of the recording.
    pub canvas: (u32, u32),
    pub filter: Filter,
    pub color_space: ColorSpace,
    pub full_range: bool,
    /// Brightness of ordinary white in an HDR recording, in nits.
    pub hdr_white: u32,
    /// The brightest an HDR recording gets, in nits.
    pub hdr_peak: u32,
    pub fps: Fps,
    pub codec: Codec,
    pub quality: Quality,
    /// What follows applies when `quality` is `Custom`.
    pub rate: Rate,
    pub custom_kbps: u32,
    pub max_kbps: u32,
    /// Quality level for `Fixed` and `Target`. Lower is better.
    pub level: u32,
    /// The rest applies always.
    pub keyframe_seconds: u32,
    /// 1 is fastest, 7 looks best.
    pub preset: u8,
    pub tuning: Tuning,
    pub multipass: Multipass,
    pub profile: Profile,
    pub look_ahead: bool,
    pub adaptive: bool,
    pub b_frames: u32,
    /// More encoder settings as text, see `encoder_options`.
    pub extra: String,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            canvas: (0, 0),
            filter: Filter::default(),
            color_space: ColorSpace::default(),
            full_range: false,
            hdr_white: 300,
            hdr_peak: 1000,
            fps: Fps::default(),
            codec: Codec::H264,
            quality: Quality::Balanced,
            rate: Rate::default(),
            custom_kbps: 20_000,
            max_kbps: 40_000,
            level: 20,
            keyframe_seconds: 2,
            preset: 4,
            tuning: Tuning::default(),
            multipass: Multipass::default(),
            profile: Profile::default(),
            look_ahead: false,
            adaptive: true,
            b_frames: 2,
            extra: String::new(),
        }
    }
}

/// Names for the encoder's text options, their range and what they do.
pub const ENCODER_OPTIONS: [(&str, u32, u32, &str); 12] = [
    ("aq-strength", 1, 15, "how hard adaptive quality works"),
    ("min-qp", 0, 51, "never better than this"),
    ("max-qp", 0, 51, "never worse than this"),
    ("init-qp", 0, 51, "where the first frame starts"),
    ("vbv", 100, 2_000_000, "buffer in kbit"),
    ("maxrate", 100, 600_000, "peak in kbps"),
    ("lookahead", 1, 32, "frames to plan ahead"),
    ("gop", 1, 3_600, "frames between keyframes"),
    ("strict-gop", 0, 1, "even bits for every keyframe interval"),
    ("nonref-p", 0, 1, "allows P-frames nothing refers to"),
    ("no-i-adapt", 0, 1, "no extra keyframes in look-ahead"),
    ("no-b-adapt", 0, 1, "always the same number of B-frames"),
];

/// Reads options such as `aq-strength=8 max-qp=30`. An error names what is wrong.
pub fn encoder_options(text: &str) -> Result<Vec<(&'static str, u32)>, String> {
    let words = text.split([' ', ',', ':', '\n']).filter(|w| !w.is_empty());
    words
        .map(|w| {
            let (name, value) = w.split_once('=').ok_or(format!("\"{w}\" needs a value, like {w}=1"))?;
            let name = name.trim_start_matches('-').replace('_', "-").to_lowercase();
            let o = ENCODER_OPTIONS.iter().find(|o| o.0 == name).ok_or(format!("There is no option called \"{name}\""))?;
            let v = value.parse().ok().filter(|v| (o.1..=o.2).contains(v));
            Ok((o.0, v.ok_or(format!("{name} goes from {} to {}", o.1, o.2))?))
        })
        .collect()
}

impl VideoSettings {
    pub fn canvas_size(&self) -> (u32, u32) {
        if self.canvas.0 == 0 || self.canvas.1 == 0 { (self.width, self.height) } else { self.canvas }
    }

    /// The rate control in effect.
    pub fn rate(&self) -> Rate {
        if self.quality == Quality::Custom { self.rate } else { Rate::Variable }
    }

    /// Target bitrate. Scales with pixel rate, but sub-linearly in frame rate because
    /// neighbouring frames get more alike as the rate goes up.
    pub fn bitrate_kbps(&self) -> u32 {
        let base = match self.quality {
            Quality::Custom => return self.custom_kbps.clamp(1_000, 300_000),
            Quality::Compact => 9_000.0,
            Quality::Balanced => 18_000.0,
            Quality::High => 36_000.0,
        };
        let pixels = (self.width * self.height) as f64 / (1920.0 * 1080.0);
        let rate = (self.fps.as_f64() / 60.0).powf(0.7);
        let codec = if self.codec == Codec::Hevc { 0.7 } else { 1.0 };
        ((base * pixels.powf(0.85) * rate * codec) as u32).clamp(1_000, 300_000)
    }

    /// Highest bitrate the encoder may reach.
    pub fn peak_kbps(&self) -> u32 {
        match self.quality {
            Quality::Custom => self.max_kbps.max(if self.rate == Rate::Target { 1_000 } else { self.custom_kbps }),
            _ => self.bitrate_kbps().saturating_mul(2),
        }
    }

    /// The bitrate a recording will average, when that is known beforehand.
    pub fn expected_kbps(&self) -> Option<u32> {
        matches!(self.rate(), Rate::Constant | Rate::Variable).then(|| self.bitrate_kbps())
    }

    /// Frames from one keyframe to the next.
    pub fn keyframe_interval(&self) -> u32 {
        let seconds = if self.keyframe_seconds == 0 { 2 } else { self.keyframe_seconds };
        ((self.fps.as_f64() * seconds as f64).round() as u32).max(1)
    }

    /// Baseline has no B-frames, low latency cannot wait for them and lossless does not gain.
    pub fn b_frames(&self) -> u32 {
        let none = self.codec == Codec::H264 && self.profile == Profile::Baseline
            || self.rate() == Rate::Lossless
            || self.tuning != Tuning::Quality;
        if none { 0 } else { self.b_frames.min(4) }
    }
}

/// When a channel is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Talk {
    #[default]
    Always,
    /// Only while its key is held.
    PushToTalk,
    /// Except while its key is held.
    PushToMute,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioChannel {
    pub enabled: bool,
    /// Windows endpoint id. `None` follows the default device.
    pub device: Option<String>,
    /// Fader position in decibels.
    pub gain_db: f32,
    pub muted: bool,
    pub noise_suppression: bool,
    pub talk: Talk,
    /// Keeps the channel as it is this long after the key is let go.
    pub talk_delay_ms: u32,
    /// Plays the channel on the monitoring device.
    pub monitor: bool,
    /// Which tracks the channel goes to with a custom track layout, one bit each.
    pub tracks: u8,
}

impl Default for AudioChannel {
    fn default() -> Self {
        Self {
            enabled: true,
            device: None,
            gain_db: 0.0,
            muted: false,
            noise_suppression: false,
            talk: Talk::Always,
            talk_delay_ms: 200,
            monitor: false,
            tracks: 1,
        }
    }
}

pub const CHANNELS: usize = 6;
pub const TRACKS: usize = 6;

/// Every channel in mixer order, with whether it is a microphone.
pub const CHANNEL_NAMES: [(&str, bool); CHANNELS] =
    [("Desktop", false), ("Mic", true), ("Desktop 2", false), ("Mic 2", true), ("Mic 3", true), ("Mic 4", true)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TrackLayout {
    /// Everything in one track.
    #[default]
    Mixed,
    /// The mix, then each device by itself.
    Separate,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackSettings {
    pub name: String,
    pub kbps: u32,
}

impl Default for TrackSettings {
    fn default() -> Self {
        Self { name: String::new(), kbps: 320 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Decay {
    #[default]
    Fast,
    Medium,
    Slow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// In the order of `CHANNEL_NAMES`.
    pub channels: [AudioChannel; CHANNELS],
    pub mono: bool,
    /// Of the files: 44100 or 48000.
    pub sample_rate: u32,
    pub layout: TrackLayout,
    pub bitrate_kbps: u32,
    /// Names and quality for a custom layout.
    pub tracks: [TrackSettings; TRACKS],
    pub meter_decay: Decay,
    /// Meters catch peaks between samples too.
    pub true_peak: bool,
    pub monitor_device: Option<String>,
    /// Stops Windows from turning other sounds down during calls.
    pub no_ducking: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        let extra = AudioChannel { enabled: false, ..Default::default() };
        let mic = AudioChannel { noise_suppression: true, ..Default::default() };
        let extra_mic = AudioChannel { enabled: false, ..mic.clone() };
        Self {
            channels: [AudioChannel::default(), mic, extra, extra_mic.clone(), extra_mic.clone(), extra_mic],
            mono: false,
            layout: TrackLayout::Mixed,
            sample_rate: 48_000,
            bitrate_kbps: 320,
            tracks: Default::default(),
            meter_decay: Decay::Fast,
            true_peak: false,
            monitor_device: None,
            no_ducking: true,
        }
    }
}

/// One audio track in the file: its name, bitrate, and the channels mixed into it, one bit each.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackPlan {
    pub name: String,
    pub kbps: u32,
    pub channels: u8,
}

impl AudioSettings {
    pub fn enabled(&self) -> impl Iterator<Item = usize> {
        (0..CHANNELS).filter(|i| self.channels[*i].enabled)
    }

    /// The tracks a recording gets.
    pub fn plan(&self) -> Vec<TrackPlan> {
        let on: Vec<usize> = self.enabled().collect();
        if on.is_empty() {
            return Vec::new();
        }
        let track = |name: &str, channels| TrackPlan { name: name.into(), kbps: self.bitrate_kbps, channels };
        let mix = track("Mix", on.iter().fold(0, |m, i| m | 1 << i));
        match self.layout {
            TrackLayout::Mixed => vec![mix],
            TrackLayout::Separate if on.len() < 2 => vec![mix],
            TrackLayout::Separate => {
                let single = on.iter().map(|i| track(CHANNEL_NAMES[*i].0, 1 << i));
                std::iter::once(mix).chain(single).take(TRACKS).collect()
            }
            TrackLayout::Custom => {
                let plan: Vec<_> = (0..TRACKS)
                    .filter_map(|t| {
                        let channels = on.iter().filter(|i| self.channels[**i].tracks >> t & 1 == 1);
                        let channels = channels.fold(0u8, |m, i| m | 1 << i);
                        let s = &self.tracks[t];
                        let name = if s.name.trim().is_empty() { format!("Track {}", t + 1) } else { s.name.clone() };
                        (channels != 0).then_some(TrackPlan { name, kbps: s.kbps, channels })
                    })
                    .collect();
                // Leaving every box empty would silently record no sound.
                if plan.is_empty() { vec![mix] } else { plan }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplaySettings {
    pub enabled: bool,
    pub seconds: u32,
    /// Hard ceiling on the memory the buffer may use.
    pub max_mb: u32,
    pub when_full: WhenFull,
    /// Begin again from nothing once a clip was taken.
    pub clear_after_save: bool,
    pub prefix: String,
    pub suffix: String,
}

/// What the replay buffer does once it holds its full length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WhenFull {
    #[default]
    StartOver,
    KeepLatest,
}

impl ReplaySettings {
    /// Whether a buffer made for `other` can go on under these settings.
    pub fn same_buffer(&self, other: &Self) -> bool {
        let key = |s: &Self| (s.enabled, s.seconds, s.max_mb, s.when_full);
        key(self) == key(other)
    }
}

impl Default for ReplaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 60,
            max_mb: 512,
            when_full: WhenFull::StartOver,
            clear_after_save: true,
            prefix: "Replay".into(),
            suffix: String::new(),
        }
    }
}

/// How one scene turns into the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TransitionKind {
    Cut,
    #[default]
    Fade,
    Black,
    Slide,
    Cover,
    Wipe,
    Zoom,
}

impl TransitionKind {
    pub const ALL: [(Self, &str); 7] = [
        (Self::Cut, "Cut"),
        (Self::Fade, "Fade"),
        (Self::Black, "Through black"),
        (Self::Slide, "Slide"),
        (Self::Cover, "Cover"),
        (Self::Wipe, "Wipe"),
        (Self::Zoom, "Zoom"),
    ];

    pub fn has_direction(self) -> bool {
        matches!(self, Self::Slide | Self::Cover | Self::Wipe)
    }
}

/// Where the new scene moves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransitionSettings {
    pub kind: TransitionKind,
    pub ms: u32,
    pub direction: Direction,
    /// In studio mode, the scene that was on the air becomes the preview.
    pub swap: bool,
}

impl Default for TransitionSettings {
    fn default() -> Self {
        Self { kind: TransitionKind::Fade, ms: 300, direction: Direction::Left, swap: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum Service {
    #[default]
    Twitch,
    YouTube,
    Kick,
    Facebook,
    Restream,
    Custom,
}

/// What a streaming service is called, where streams go, and what it accepts.
pub struct ServiceInfo {
    pub name: &'static str,
    /// Empty when the user has to copy it from the service.
    pub url: &'static str,
    /// The page that shows the stream key.
    pub key_page: &'static str,
    pub max_kbps: u32,
    pub max_audio_kbps: u32,
    pub hevc: bool,
}

impl Service {
    pub const ALL: [Self; 6] =
        [Self::Twitch, Self::YouTube, Self::Kick, Self::Facebook, Self::Restream, Self::Custom];

    pub fn info(self) -> ServiceInfo {
        let (name, url, key_page, max_kbps, max_audio_kbps, hevc) = match self {
            Self::Twitch => (
                "Twitch",
                "rtmps://ingest.global-contribute.live-video.net:443/app",
                "https://dashboard.twitch.tv/settings/stream",
                6_000,
                320,
                false,
            ),
            Self::YouTube => (
                "YouTube",
                "rtmps://a.rtmps.youtube.com:443/live2",
                "https://www.youtube.com/live_dashboard",
                51_000,
                160,
                true,
            ),
            Self::Kick => ("Kick", "", "https://dashboard.kick.com", 8_000, 320, false),
            Self::Facebook => (
                "Facebook Live",
                "rtmps://rtmp-api.facebook.com:443/rtmp",
                "https://www.facebook.com/live/producer",
                9_000,
                128,
                false,
            ),
            Self::Restream => ("Restream", "rtmp://live.restream.io/live", "https://app.restream.io", 51_000, 320, false),
            Self::Custom => ("Another server", "", "", 100_000, 320, true),
        };
        ServiceInfo { name, url, key_page, max_kbps, max_audio_kbps, hevc }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamSettings {
    pub service: Service,
    /// Addresses for services that need one, and keys, which are encrypted. By service.
    pub servers: BTreeMap<Service, String>,
    pub keys: BTreeMap<Service, String>,
    /// Size of the stream, or zero for the size of the recording.
    pub size: (u32, u32),
    pub kbps: u32,
    pub codec: Codec,
    pub preset: u8,
    pub b_frames: u32,
    pub look_ahead: bool,
    pub extra: String,
    pub keyframe_seconds: u32,
    pub audio_kbps: u32,
    /// Sends one track of a custom layout instead of everything.
    pub track: Option<usize>,
    pub delay_seconds: u32,
    pub reconnect: bool,
    pub retry_seconds: u32,
    pub retries: u32,
    /// Lowers the bitrate while the connection is weak.
    pub adapt: bool,
    pub network: Network,
    pub record_too: bool,
    /// Lets a recording that began with the stream outlive it.
    pub keep_recording: bool,
    pub replay_too: bool,
    pub confirm_start: bool,
    pub confirm_stop: bool,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            service: Service::Twitch,
            servers: BTreeMap::new(),
            keys: BTreeMap::new(),
            size: (0, 0),
            kbps: 6_000,
            codec: Codec::H264,
            preset: 5,
            b_frames: 2,
            look_ahead: false,
            extra: String::new(),
            keyframe_seconds: 2,
            audio_kbps: 160,
            track: None,
            delay_seconds: 0,
            reconnect: true,
            retry_seconds: 2,
            retries: 25,
            adapt: true,
            network: Network::Any,
            record_too: false,
            keep_recording: true,
            replay_too: false,
            confirm_start: false,
            confirm_stop: true,
        }
    }
}

impl StreamSettings {
    /// Where the stream goes.
    pub fn url(&self) -> String {
        let own = self.servers.get(&self.service).map(|s| s.trim()).unwrap_or("");
        if own.is_empty() { self.service.info().url.into() } else { own.into() }
    }

    /// Whether everything needed to go live is there.
    pub fn ready(&self) -> bool {
        !self.url().is_empty() && (self.service == Service::Custom || self.keys.contains_key(&self.service))
    }

    pub fn key(&self) -> String {
        self.keys.get(&self.service).map(|k| crate::stream::secret::reveal(k)).unwrap_or_default()
    }

    /// The picture to send, given the one that is recorded.
    pub fn video(&self, main: &VideoSettings) -> VideoSettings {
        // Services take 60 frames a second at most, so faster recordings send every other one.
        let fps = if main.fps.as_f64() > 60.5 { Fps::new(main.fps.num, main.fps.den * 2) } else { main.fps };
        let (width, height) = if self.size.0 == 0 { (main.width, main.height) } else { self.size };
        VideoSettings {
            width,
            height,
            fps,
            codec: if self.service.info().hevc { self.codec } else { Codec::H264 },
            quality: Quality::Custom,
            rate: Rate::Constant,
            custom_kbps: self.kbps,
            max_kbps: self.kbps,
            keyframe_seconds: self.keyframe_seconds,
            preset: self.preset,
            tuning: Tuning::Quality,
            multipass: Multipass::Quarter,
            profile: Profile::High,
            look_ahead: self.look_ahead,
            extra: self.extra.clone(),
            adaptive: true,
            b_frames: self.b_frames,
            // Hardly any viewer has HDR, so they get a picture made for ordinary screens.
            color_space: if main.color_space.hdr() { ColorSpace::Rec709 } else { main.color_space },
            ..main.clone()
        }
    }

    /// The sound to send.
    pub fn plan(&self, a: &AudioSettings) -> Vec<TrackPlan> {
        let all = a.enabled().fold(0u8, |m, i| m | 1 << i);
        let one = |t: usize| a.enabled().filter(|i| a.channels[*i].tracks >> t & 1 == 1).fold(0u8, |m, i| m | 1 << i);
        let channels = match self.track {
            Some(t) if a.layout == TrackLayout::Custom => one(t),
            _ => all,
        };
        let track = TrackPlan { name: "Stream".into(), kbps: self.audio_kbps, channels };
        if channels == 0 { vec![] } else { vec![track] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Split {
    #[default]
    Off,
    Time,
    Size,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    /// `None` means the user's Videos folder.
    pub folder: Option<PathBuf>,
    /// File name with `{game}`, `{date}` and other tokens.
    pub pattern: String,
    pub no_spaces: bool,
    pub overwrite: bool,
    pub folder_per_game: bool,
    /// Starts a new file every so often.
    pub split: Split,
    pub split_minutes: u32,
    pub split_mb: u32,
    /// Warn below this much free space.
    pub low_disk_gb: u32,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            folder: None,
            pattern: DEFAULT_PATTERN.into(),
            no_spaces: false,
            overwrite: false,
            folder_per_game: false,
            split: Split::Off,
            split_minutes: 30,
            split_mb: 4096,
            low_disk_gb: 10,
        }
    }
}

pub const DEFAULT_PATTERN: &str = "{game} {date} {time}";

/// Key combinations by action, as text such as `Ctrl+Alt+F9`. See `hotkeys::Action`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Hotkeys(pub BTreeMap<String, Vec<String>>);

impl Default for Hotkeys {
    fn default() -> Self {
        let keys = [
            ("record", "Ctrl+Alt+F9"),
            ("pause", "Ctrl+Alt+F10"),
            ("save-replay", "Ctrl+Alt+F8"),
            ("mute:1", "Ctrl+Alt+M"),
        ];
        Self(keys.iter().map(|(a, k)| (a.to_string(), vec![k.to_string()])).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HotkeyFocus {
    #[default]
    Always,
    /// Off while Kestrel is the active window.
    NotInKestrel,
    OnlyInKestrel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorPreset {
    /// Colors from the theme.
    #[default]
    Theme,
    /// Blue to orange, for red-green color blindness.
    BlueOrange,
    /// For blue-yellow color blindness.
    TealRed,
    HighContrast,
    Custom,
}

/// Outline and meter colors, as RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signals {
    pub selected: [u8; 3],
    pub cropped: [u8; 3],
    pub hovered: [u8; 3],
    pub quiet: [u8; 3],
    pub good: [u8; 3],
    pub loud: [u8; 3],
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            selected: [0xff, 0x30, 0x30],
            cropped: [0x30, 0xd0, 0x40],
            hovered: [0x20, 0x90, 0xff],
            quiet: [0x2f, 0xbf, 0x3f],
            good: [0xf0, 0xa8, 0x1c],
            loud: [0xe8, 0x40, 0x3a],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Priority {
    High,
    AboveNormal,
    #[default]
    Normal,
    BelowNormal,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    /// Follows Windows.
    #[default]
    System,
    English,
    Spanish,
}

/// Which new versions the app mentions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Updates {
    #[default]
    Stable,
    /// Previews too.
    Beta,
    Off,
}

/// The finish of the main icons. The drawings are the same in all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconSet {
    /// Thin lines.
    Line,
    /// Lines, with the details in the accent.
    TwoTone,
    /// Lines over a light wash of the accent.
    Duotone,
    /// Filled shapes.
    Solid,
    /// Filled shapes running from one accent to the other.
    Gradient,
    /// Flat drawings in color.
    Color,
    /// Lines on a tinted tile.
    Soft,
    /// Lines in a thin frame.
    Outline,
    /// Lines on a recessed tile.
    Inset,
    /// White shapes on colored tiles.
    Tile,
    /// Shapes on tiles in the accent.
    Slab,
    /// White lines on colored discs.
    Disc,
    /// Lines on a pane of clear glass.
    Glass,
    /// Polished shapes on dark metal.
    Metal,
    /// Shapes on a silver button.
    Silver,
    /// Lines of light.
    Neon,
    /// Hard squares.
    Pixel,
}

impl IconSet {
    pub const ALL: [(Self, &'static str); 17] = [
        (Self::Line, "Line"),
        (Self::TwoTone, "Two-tone"),
        (Self::Duotone, "Duotone"),
        (Self::Solid, "Solid"),
        (Self::Gradient, "Gradient"),
        (Self::Color, "Flat color"),
        (Self::Soft, "Soft tile"),
        (Self::Outline, "Framed"),
        (Self::Inset, "Recessed"),
        (Self::Tile, "Colored tile"),
        (Self::Slab, "Accent tile"),
        (Self::Disc, "Disc"),
        (Self::Glass, "Glass"),
        (Self::Metal, "Metal"),
        (Self::Silver, "Silver"),
        (Self::Neon, "Neon"),
        (Self::Pixel, "Pixel"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Corners {
    #[default]
    Theme,
    Square,
    Soft,
    Round,
}

/// How much of the theme's background picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Backdrop {
    #[default]
    Full,
    Subtle,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Typeface {
    #[default]
    SegoeUi,
    Bahnschrift,
    Calibri,
    Tahoma,
    Trebuchet,
    Verdana,
    Consolas,
}

impl Typeface {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::SegoeUi, "Segoe UI"),
        (Self::Bahnschrift, "Bahnschrift"),
        (Self::Calibri, "Calibri"),
        (Self::Tahoma, "Tahoma"),
        (Self::Trebuchet, "Trebuchet MS"),
        (Self::Verdana, "Verdana"),
        (Self::Consolas, "Consolas"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DockSize {
    Small,
    #[default]
    Normal,
    Tall,
}

/// Where notices appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub language: Language,
    pub updates: Updates,
    /// When the app last looked, in days since 1970.
    pub updates_checked: u64,
    pub theme: String,
    /// Overrides the theme's accent, as RGB.
    pub accent: Option<[u8; 3]>,
    /// Uses `day_theme` while Windows is in light mode, and `theme` in dark mode.
    pub follow_windows: bool,
    pub day_theme: String,
    /// Overrides the finish of the theme's icons.
    pub icons: Option<IconSet>,
    pub corners: Corners,
    pub backdrop: Backdrop,
    /// Panels let nothing through.
    pub solid_panels: bool,
    pub typeface: Typeface,
    /// Size of everything, in percent.
    pub scale: u32,
    pub nav_right: bool,
    pub nav_labels: bool,
    pub show_scenes: bool,
    pub show_sources: bool,
    pub show_mixer: bool,
    pub dock: DockSize,
    pub notices: Corner,
    pub notice_seconds: u32,
    /// Only mention what went wrong.
    pub quiet: bool,
    /// Short tones when a recording starts or stops and when a replay is saved.
    pub sounds: bool,
    /// Seconds to count down before a recording starts.
    pub countdown: u32,
    pub on_top: bool,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub remember_window: bool,
    /// Left, top, right and bottom edge in pixels, and whether it filled the screen.
    pub window: Option<([i32; 4], bool)>,
    pub animations: bool,
    pub preview_fps: u32,
    /// Stop drawing the preview while another app covers the screen.
    pub pause_preview_in_game: bool,
    /// Turned off, the preview is never drawn.
    pub preview: bool,
    pub silent_mic_alert: bool,
    pub snapping: bool,
    /// How close an item must come to snap, in screen points.
    pub snap_distance: u32,
    pub snap_edges: bool,
    pub snap_center: bool,
    pub snap_sources: bool,
    pub show_stats: bool,
    /// Prepares scenes in a preview before they go on the air.
    pub studio_mode: bool,
    pub hide_from_capture: bool,
    pub confirm_stop: bool,
    pub confirm_quit: bool,
    pub hotkey_focus: HotkeyFocus,
    pub priority: Priority,
    pub colors: ColorPreset,
    pub custom_colors: Signals,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: "Obsidian".into(),
            accent: None,
            follow_windows: false,
            day_theme: "Porcelain".into(),
            icons: None,
            corners: Corners::Theme,
            backdrop: Backdrop::Full,
            solid_panels: false,
            typeface: Typeface::SegoeUi,
            scale: 100,
            nav_right: false,
            nav_labels: true,
            show_scenes: true,
            show_sources: true,
            show_mixer: true,
            dock: DockSize::Normal,
            notices: Corner::TopRight,
            notice_seconds: 6,
            quiet: false,
            sounds: false,
            countdown: 0,
            on_top: false,
            start_with_windows: false,
            start_minimized: false,
            remember_window: true,
            window: None,
            animations: true,
            preview_fps: 60,
            pause_preview_in_game: true,
            preview: true,
            silent_mic_alert: true,
            snapping: true,
            snap_distance: 8,
            snap_edges: true,
            snap_center: true,
            snap_sources: true,
            show_stats: false,
            studio_mode: false,
            language: Language::default(),
            updates: Updates::default(),
            updates_checked: 0,
            hide_from_capture: false,
            confirm_stop: false,
            confirm_quit: true,
            hotkey_focus: HotkeyFocus::Always,
            priority: Priority::Normal,
            colors: ColorPreset::Theme,
            custom_colors: Signals::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub replay: ReplaySettings,
    pub stream: StreamSettings,
    pub transition: TransitionSettings,
    pub output: OutputSettings,
    pub hotkeys: Hotkeys,
    pub ui: UiSettings,
}

impl Settings {
    /// Pulls hand-edited or damaged values back into the supported range.
    pub fn sanitize(&mut self) {
        let v = &mut self.video;
        v.width = v.width.clamp(320, MAX_WIDTH) & !1;
        v.height = v.height.clamp(240, MAX_HEIGHT) & !1;
        v.fps = v.fps.sanitized();
        v.custom_kbps = v.custom_kbps.clamp(1_000, 300_000);
        v.max_kbps = v.max_kbps.clamp(1_000, 600_000);
        v.level = v.level.clamp(1, 51);
        v.preset = v.preset.clamp(1, 7);
        v.keyframe_seconds = v.keyframe_seconds.min(20);
        v.b_frames = v.b_frames.min(4);
        if v.canvas != (0, 0) {
            v.canvas = (v.canvas.0.clamp(320, MAX_WIDTH) & !1, v.canvas.1.clamp(240, MAX_HEIGHT) & !1);
            // Another shape would come out stretched.
            let (a, b) = (v.canvas.0 as f64 / v.canvas.1 as f64, v.width as f64 / v.height as f64);
            if (a / b - 1.0).abs() > 0.01 || v.canvas == (v.width, v.height) {
                v.canvas = (0, 0);
            }
        }
        v.hdr_white = v.hdr_white.clamp(80, 480);
        v.hdr_peak = v.hdr_peak.clamp(400, 10_000);
        // Only HEVC files play back lossless or in HDR in ordinary players.
        if v.rate() == Rate::Lossless || v.color_space.hdr() {
            v.codec = Codec::Hevc;
        }

        self.transition.ms = self.transition.ms.clamp(50, 5_000);
        let (main, s) = (&self.video, &mut self.stream);
        s.kbps = s.kbps.clamp(1_000, 100_000);
        s.preset = s.preset.clamp(1, 7);
        s.b_frames = s.b_frames.min(4);
        s.keyframe_seconds = s.keyframe_seconds.clamp(1, 10);
        s.delay_seconds = s.delay_seconds.min(1800);
        s.retry_seconds = s.retry_seconds.clamp(1, 60);
        s.retries = s.retries.clamp(1, 10_000);
        s.track = s.track.filter(|t| *t < TRACKS);
        if !BITRATES.contains(&s.audio_kbps) {
            s.audio_kbps = 160;
        }
        if s.size != (0, 0) {
            s.size = (s.size.0.clamp(320, MAX_WIDTH) & !1, s.size.1.clamp(180, MAX_HEIGHT) & !1);
            // Another shape would come out stretched.
            let (a, b) = (s.size.0 as f64 / s.size.1 as f64, main.width as f64 / main.height as f64);
            if (a / b - 1.0).abs() > 0.01 || s.size == (main.width, main.height) {
                s.size = (0, 0);
            }
        }

        self.replay.seconds = self.replay.seconds.clamp(5, 1200);
        self.replay.max_mb = self.replay.max_mb.clamp(64, 8192);
        self.ui.preview_fps = self.ui.preview_fps.clamp(10, 120);
        self.ui.snap_distance = self.ui.snap_distance.clamp(1, 60);
        self.ui.scale = self.ui.scale.clamp(80, 150);
        self.ui.notice_seconds = self.ui.notice_seconds.clamp(2, 30);
        self.ui.countdown = self.ui.countdown.min(30);
        self.output.split_minutes = self.output.split_minutes.clamp(1, 1440);
        self.output.split_mb = self.output.split_mb.clamp(50, 1_000_000);
        for ch in &mut self.audio.channels {
            ch.talk_delay_ms = ch.talk_delay_ms.min(2000);
            ch.gain_db = if ch.gain_db.is_finite() { ch.gain_db.clamp(-60.0, 12.0) } else { 0.0 };
        }
        let a = &mut self.audio;
        for kbps in a.tracks.iter_mut().map(|t| &mut t.kbps).chain([&mut a.bitrate_kbps]) {
            if !BITRATES.contains(kbps) {
                *kbps = 320;
            }
        }
        if a.sample_rate != 44_100 {
            a.sample_rate = 48_000;
        }

    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SourceKind {
    /// Follows whichever game or app is running fullscreen.
    Game,
    Window {
        title: String,
        exe: String,
    },
    Screen {
        /// Device name such as `\\.\DISPLAY1`. Empty means the primary screen.
        device: String,
        cursor: bool,
    },
    Webcam {
        name: String,
        link: String,
    },
    /// A web page, or an HTML file.
    Browser {
        url: String,
        size: (u32, u32),
        #[serde(default)]
        css: String,
        #[serde(default)]
        muted: bool,
        /// Stays loaded while another scene is shown.
        #[serde(default)]
        keep: bool,
    },
    Image {
        path: PathBuf,
    },
    Text {
        text: String,
        font: String,
        size: f32,
        color: [u8; 4],
        bold: bool,
    },
    Color {
        color: [u8; 4],
    },
}

/// Lets the canvas show through, and hides scroll bars.
pub const DEFAULT_CSS: &str = "body { background-color: rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }";

impl SourceKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Window { .. } => "Window",
            Self::Screen { .. } => "Screen",
            Self::Webcam { .. } => "Webcam",
            Self::Browser { .. } => "Browser",
            Self::Image { .. } => "Image",
            Self::Text { .. } => "Text",
            Self::Color { .. } => "Color",
        }
    }
}

/// Placement in canvas pixels. Crop is in source pixels, taken off each edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub crop_l: f32,
    pub crop_t: f32,
    pub crop_r: f32,
    pub crop_b: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub opacity: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            crop_l: 0.0,
            crop_t: 0.0,
            crop_r: 0.0,
            crop_b: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
        }
    }
}

impl Transform {
    /// Largest centered placement that keeps the source's shape.
    pub fn fit(mut self, src: (f32, f32), canvas: (f32, f32)) -> Self {
        let sw = (src.0 - self.crop_l - self.crop_r).max(1.0);
        let sh = (src.1 - self.crop_t - self.crop_b).max(1.0);
        let scale = (canvas.0 / sw).min(canvas.1 / sh);
        self.w = sw * scale;
        self.h = sh * scale;
        self.x = (canvas.0 - self.w) / 2.0;
        self.y = (canvas.1 - self.h) / 2.0;
        self
    }
}

/// How an item is placed until the user moves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Layout {
    /// As large as the canvas allows, refitted whenever the source changes size.
    Fit,
    /// Natural size, centered, shrunk only if it would not fit.
    Center,
    /// Exactly where `Transform` says. A zero size means natural size.
    #[default]
    Free,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub name: String,
    pub kind: SourceKind,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub layout: Layout,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
}

impl Item {
    /// Where the item lands on the canvas, given its source's current size.
    pub fn placement(&self, src: (f32, f32), canvas: (f32, f32)) -> Transform {
        let mut t = self.transform;
        let w = (src.0 - t.crop_l - t.crop_r).max(1.0);
        let h = (src.1 - t.crop_t - t.crop_b).max(1.0);
        match self.layout {
            Layout::Fit => t.fit(src, canvas),
            Layout::Center => {
                let scale = (canvas.0 / w).min(canvas.1 / h).min(1.0);
                (t.w, t.h) = (w * scale, h * scale);
                (t.x, t.y) = ((canvas.0 - t.w) / 2.0, (canvas.1 - t.h) / 2.0);
                t
            }
            Layout::Free => {
                if t.w <= 0.0 || t.h <= 0.0 {
                    (t.w, t.h) = (w, h);
                }
                t
            }
        }
    }
}

fn yes() -> bool {
    true
}

/// Items are stored bottom to top.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    /// Canvas the item positions refer to.
    pub canvas: (u32, u32),
    pub scenes: Vec<Scene>,
    pub active: u64,
    pub next_id: u64,
}

impl Default for Project {
    fn default() -> Self {
        let screen = Item {
            id: 2,
            name: "Screen".into(),
            kind: SourceKind::Screen { device: String::new(), cursor: true },
            transform: Transform::default(),
            layout: Layout::Fit,
            visible: true,
            locked: false,
        };
        Self {
            canvas: (1920, 1080),
            scenes: vec![Scene { id: 1, name: "Main".into(), items: vec![screen] }],
            active: 1,
            next_id: 3,
        }
    }
}

impl Project {
    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn scene(&self) -> &Scene {
        self.scenes.iter().find(|s| s.id == self.active).unwrap_or(&self.scenes[0])
    }

    pub fn scene_mut(&mut self) -> &mut Scene {
        let i = self.scenes.iter().position(|s| s.id == self.active).unwrap_or(0);
        &mut self.scenes[i]
    }

    pub fn item_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.scene_mut().items.iter_mut().find(|i| i.id == id)
    }

    pub fn add_scene(&mut self, name: &str) -> u64 {
        let id = self.new_id();
        let name = self.unique_scene_name(name);
        self.scenes.push(Scene { id, name, items: Vec::new() });
        self.active = id;
        id
    }

    /// Removes a scene. The last one always stays.
    pub fn remove_scene(&mut self, id: u64) -> bool {
        if self.scenes.len() < 2 {
            return false;
        }
        let Some(i) = self.scenes.iter().position(|s| s.id == id) else { return false };
        self.scenes.remove(i);
        if self.active == id {
            self.active = self.scenes[i.min(self.scenes.len() - 1)].id;
        }
        true
    }

    pub fn duplicate_scene(&mut self, id: u64) -> Option<u64> {
        let mut copy = self.scenes.iter().find(|s| s.id == id)?.clone();
        copy.id = self.new_id();
        copy.name = self.unique_scene_name(&copy.name);
        for item in &mut copy.items {
            item.id = self.next_id;
            self.next_id += 1;
        }
        let new = copy.id;
        self.scenes.push(copy);
        self.active = new;
        Some(new)
    }

    fn unique_scene_name(&self, name: &str) -> String {
        let taken = |n: &str| self.scenes.iter().any(|s| s.name == n);
        if !taken(name) {
            return name.to_string();
        }
        (2..).map(|i| format!("{name} {i}")).find(|n| !taken(n)).unwrap()
    }

    pub fn add_item(&mut self, name: &str, kind: SourceKind) -> u64 {
        let id = self.new_id();
        let layout = match kind {
            SourceKind::Text { .. } | SourceKind::Image { .. } => Layout::Center,
            _ => Layout::Fit,
        };
        let item = Item {
            id,
            name: name.to_string(),
            kind,
            transform: Transform::default(),
            layout,
            visible: true,
            locked: false,
        };
        self.scene_mut().items.push(item);
        id
    }

    /// Rescales every item when the canvas changes, so layouts survive a resolution switch.
    pub fn set_canvas(&mut self, w: u32, h: u32) {
        let (ow, oh) = self.canvas;
        if (ow, oh) == (w, h) || w == 0 || h == 0 {
            return;
        }
        let scale = (w as f32 / ow as f32).min(h as f32 / oh as f32);
        let dx = (w as f32 - ow as f32 * scale) / 2.0;
        let dy = (h as f32 - oh as f32 * scale) / 2.0;
        for item in self.scenes.iter_mut().flat_map(|s| &mut s.items) {
            let t = &mut item.transform;
            t.x = t.x * scale + dx;
            t.y = t.y * scale + dy;
            t.w *= scale;
            t.h *= scale;
            if let SourceKind::Text { size, .. } = &mut item.kind {
                *size *= scale;
            }
        }
        self.canvas = (w, h);
    }

    pub fn sanitize(&mut self) {
        if self.scenes.is_empty() || self.canvas.0 == 0 || self.canvas.1 == 0 {
            *self = Self::default();
            return;
        }
        if !self.scenes.iter().any(|s| s.id == self.active) {
            self.active = self.scenes[0].id;
        }
        let max = self.scenes.iter().flat_map(|s| s.items.iter().map(|i| i.id).chain([s.id])).max();
        self.next_id = self.next_id.max(max.unwrap_or(0) + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoder_options_are_read_and_explained() {
        let all = encoder_options("aq-strength=8, --max_qp=30\ngop=90").unwrap();
        assert_eq!(all, [("aq-strength", 8), ("max-qp", 30), ("gop", 90)]);
        assert!(encoder_options("").unwrap().is_empty());
        for (text, why) in [("gop", "needs a value"), ("speed=1", "no option"), ("max-qp=99", "0 to 51"), ("gop=x", "1 to")] {
            assert!(encoder_options(text).unwrap_err().contains(why));
        }
    }

    #[test]
    fn the_stream_follows_the_recording_within_limits() {
        let mut s = Settings::default();
        s.video.fps = Fps::new(120, 1);
        s.stream.codec = Codec::Hevc;
        s.stream.size = (1280, 720);
        s.sanitize();
        let v = s.stream.video(&s.video);
        assert_eq!((v.width, v.height, v.fps.as_f64(), v.codec), (1280, 720, 60.0, Codec::H264));
        assert_eq!((v.rate(), v.bitrate_kbps(), v.keyframe_interval()), (Rate::Constant, 6000, 120));
        // Every frame of the stream falls on one of the recording.
        assert!((0..1000).all(|n| v.fps.frame_time(n) == s.video.fps.frame_time(2 * n)));
        s.stream.service = Service::YouTube;
        assert_eq!(s.stream.video(&s.video).codec, Codec::Hevc);
        s.stream.size = (1000, 1000);
        s.sanitize();
        assert_eq!(s.stream.size, (0, 0), "another shape");
        for service in Service::ALL {
            let url = service.info().url;
            assert!(url.is_empty() || crate::stream::rtmp::Address::parse(url).is_ok(), "{url}");
        }
        assert_eq!(s.stream.plan(&s.audio)[0].channels, 0b11);
        s.audio.layout = TrackLayout::Custom;
        s.audio.channels[1].tracks = 2;
        s.stream.track = Some(1);
        assert_eq!(s.stream.plan(&s.audio)[0].channels, 0b10);
    }

    #[test]
    fn defaults_match_the_spec() {
        let s = Settings::default();
        assert_eq!((s.video.width, s.video.height), (1920, 1080));
        assert_eq!(s.video.fps, Fps::new(60, 1));
        assert!(!s.replay.enabled);
        assert!(RESOLUTIONS.iter().any(|r| (r.0, r.1) == (3840, 2160)));
        assert!(FRAME_RATES.contains(&Fps::new(120, 1)));
    }

    #[test]
    fn missing_and_unknown_fields_load() {
        let s: Settings = serde_json::from_str(r#"{"video":{"width":2560,"future":1},"x":[]}"#).unwrap();
        assert_eq!(s.video.width, 2560);
        assert_eq!(s.video.height, 1080);
    }

    #[test]
    fn sanitize_limits_out_of_range_values() {
        let mut s = Settings::default();
        s.video.width = 99_999;
        s.video.height = 1081;
        s.video.fps = Fps::new(1000, 1);
        s.audio.channels[1].gain_db = f32::NAN;
        s.video.canvas = (1000, 1000);
        s.sanitize();
        assert_eq!((s.video.width, s.video.height), (3840, 1080));
        assert_eq!(s.video.fps, Fps::new(60, 1));
        assert_eq!(s.audio.channels[1].gain_db, 0.0);
        assert_eq!(s.video.canvas_size(), (3840, 1080), "a canvas of another shape is dropped");
    }

    #[test]
    fn track_plans() {
        let mut a = AudioSettings::default();
        let names = |a: &AudioSettings| a.plan().iter().map(|t| (t.name.clone(), t.channels)).collect::<Vec<_>>();
        assert_eq!(names(&a), [("Mix".into(), 0b11)]);
        a.layout = TrackLayout::Separate;
        assert_eq!(names(&a), [("Mix".into(), 0b11), ("Desktop".into(), 1), ("Mic".into(), 2)]);
        a.channels.iter_mut().for_each(|c| c.enabled = true);
        assert_eq!(a.plan().len(), TRACKS, "a file holds six tracks at most");
        a = AudioSettings { layout: TrackLayout::Custom, ..Default::default() };
        a.channels[1].tracks = 0b100;
        a.tracks[2] = TrackSettings { name: "Voice".into(), kbps: 96 };
        assert_eq!(names(&a), [("Track 1".into(), 1), ("Voice".into(), 2)]);
        a.channels.iter_mut().for_each(|c| c.tracks = 0);
        assert_eq!(names(&a), [("Mix".into(), 0b11)], "never silent by accident");
        a.channels.iter_mut().for_each(|c| c.enabled = false);
        assert!(a.plan().is_empty());
    }

    #[test]
    fn frame_times_do_not_drift() {
        assert_eq!(Fps::new(60, 1).frame_time(3600), 600_000_000);
        assert_eq!(Fps::new(60_000, 1001).frame_time(60_000), 10_010_000_000);
    }

    #[test]
    fn fit_letterboxes_and_centers() {
        let t = Transform::default().fit((1000.0, 1000.0), (1920.0, 1080.0));
        assert_eq!((t.x, t.y, t.w, t.h), (420.0, 0.0, 1080.0, 1080.0));
    }

    #[test]
    fn placement_rules() {
        let mut p = Project::default();
        let id = p.add_item("Logo", SourceKind::Image { path: "a.png".into() });
        let c = (1920.0, 1080.0);
        let t = p.item_mut(id).unwrap().placement((100.0, 50.0), c);
        assert_eq!((t.x, t.y, t.w, t.h), (910.0, 515.0, 100.0, 50.0));
        let t = p.item_mut(id).unwrap().placement((3840.0, 1080.0), c);
        assert_eq!((t.x, t.y, t.w, t.h), (0.0, 270.0, 1920.0, 540.0));
        let item = p.item_mut(id).unwrap();
        item.layout = Layout::Free;
        item.transform.x = 7.0;
        let t = item.placement((100.0, 50.0), c);
        assert_eq!((t.x, t.y, t.w, t.h), (7.0, 0.0, 100.0, 50.0));
    }

    #[test]
    fn canvas_change_keeps_layout() {
        let mut p = Project::default();
        p.scene_mut().items[0].transform = Transform { x: 960.0, y: 540.0, w: 960.0, h: 540.0, ..Default::default() };
        p.set_canvas(3840, 2160);
        let t = p.scene().items[0].transform;
        assert_eq!((t.x, t.y, t.w, t.h), (1920.0, 1080.0, 1920.0, 1080.0));
    }

    #[test]
    fn last_scene_cannot_be_removed() {
        let mut p = Project::default();
        assert!(!p.remove_scene(1));
        let id = p.add_scene("Main");
        assert_eq!(p.scene().name, "Main 2");
        assert!(p.remove_scene(id));
        assert_eq!(p.active, 1);
    }

    #[test]
    fn duplicated_scene_has_fresh_ids() {
        let mut p = Project::default();
        p.duplicate_scene(1).unwrap();
        let mut ids: Vec<_> = p.scenes.iter().flat_map(|s| s.items.iter().map(|i| i.id).chain([s.id])).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
        assert!(p.next_id > *ids.last().unwrap());
    }
}
