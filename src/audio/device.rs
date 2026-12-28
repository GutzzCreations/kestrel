//! WASAPI capture. One thread per channel reads the device, cleans up the microphone, updates the
//! meter and writes into a timestamped ring.

use super::{
    ring::{Ring, Stereo},
    to_samples,
};
use crate::{
    engine::clock,
    model::{AudioChannel, Talk},
};
use parking_lot::Mutex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::Properties::DEVPKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::{
            Audio::*,
            KernelStreaming::{SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE},
            Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        },
        System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
    },
    core::{HSTRING, PWSTR, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Desktop,
    Mic,
}

/// Values the UI changes while audio is running.
pub struct Controls {
    gain: AtomicU32,
    pub muted: AtomicBool,
    pub denoise: AtomicBool,
    /// Also look for peaks between samples.
    pub true_peak: AtomicBool,
    talk: AtomicU8,
    /// The push-to-talk key counts as held until this time, in 100 ns units.
    held_until: AtomicI64,
    talk_delay: AtomicI64,
    /// Highest sample since the meter last asked, after the fader.
    peak: AtomicU32,
    /// Set when the channel was clearly not silent. The engine clears it.
    heard: AtomicBool,
    pub connected: AtomicBool,
}

impl Controls {
    pub fn new(c: &AudioChannel) -> Self {
        let s = Self {
            gain: AtomicU32::new(0),
            muted: AtomicBool::new(false),
            denoise: AtomicBool::new(false),
            true_peak: AtomicBool::new(false),
            talk: AtomicU8::new(0),
            held_until: AtomicI64::new(0),
            talk_delay: AtomicI64::new(0),
            peak: AtomicU32::new(0),
            heard: AtomicBool::new(false),
            connected: AtomicBool::new(false),
        };
        s.apply(c);
        s
    }

    pub fn apply(&self, c: &AudioChannel) {
        let gain = if c.gain_db <= -60.0 { 0.0 } else { 10f32.powf(c.gain_db / 20.0) };
        self.gain.store(gain.to_bits(), Relaxed);
        self.muted.store(c.muted, Relaxed);
        self.denoise.store(c.noise_suppression, Relaxed);
        self.talk.store(c.talk as u8, Relaxed);
        self.talk_delay.store(c.talk_delay_ms as i64 * 10_000, Relaxed);
    }

    /// Tells the channel its push-to-talk or push-to-mute key went down or up.
    pub fn hold(&self, down: bool) {
        let until = if down { i64::MAX } else { clock::now() + self.talk_delay.load(Relaxed) };
        self.held_until.store(until, Relaxed);
    }

    /// Whether the push-to-talk or push-to-mute key keeps the channel quiet right now.
    pub fn gated(&self) -> bool {
        let held = || clock::now() < self.held_until.load(Relaxed);
        match self.talk.load(Relaxed) {
            t if t == Talk::PushToTalk as u8 => !held(),
            t if t == Talk::PushToMute as u8 => held(),
            _ => false,
        }
    }

    /// Linear gain, zero while nothing should be heard.
    pub fn gain(&self) -> f32 {
        if self.muted.load(Relaxed) || self.gated() { 0.0 } else { f32::from_bits(self.gain.load(Relaxed)) }
    }

    /// Highest level since the last call, 0 to 1 and beyond.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Relaxed))
    }

    /// The same level, left in place.
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Relaxed))
    }

    /// Whether anything above -60 dB arrived since the last call.
    pub fn heard(&self) -> bool {
        self.heard.swap(false, Relaxed)
    }

    fn raise_peak(&self, v: f32) {
        if v > 0.001 {
            self.heard.store(true, Relaxed);
        }
        // Non-negative floats order the same as their bit patterns.
        self.peak.fetch_max(v.to_bits(), Relaxed);
    }
}

pub struct Capture {
    pub ring: Arc<Mutex<Ring>>,
    pub controls: Arc<Controls>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Capture {
    pub fn start(kind: Kind, device: Option<String>, controls: Arc<Controls>) -> Self {
        let ring = Arc::new(Mutex::new(Ring::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (r, c, s) = (ring.clone(), controls.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name(format!("audio {kind:?}"))
            .stack_size(256 * 1024)
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                while !s.load(Relaxed) {
                    // Returns when the device disappears or the default device changes.
                    let result = run(kind, device.as_deref(), &r, &c, &s);
                    c.connected.store(false, Relaxed);
                    if result.is_err() && !s.load(Relaxed) {
                        std::thread::park_timeout(Duration::from_secs(1));
                    }
                }
            })
            .expect("spawn audio thread");
        Self { ring, controls, stop, thread: Some(thread) }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

fn endpoint(e: &IMMDeviceEnumerator, kind: Kind, id: Option<&str>) -> Result<IMMDevice> {
    let flow = if kind == Kind::Desktop { eRender } else { eCapture };
    unsafe {
        match id {
            Some(id) => e.GetDevice(&HSTRING::from(id)),
            None => e.GetDefaultAudioEndpoint(flow, eConsole),
        }
    }
}

/// Highest absolute sample.
fn sample_peak(samples: &[Stereo]) -> f32 {
    samples.iter().flatten().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Highest level the sound reaches between samples too, by filling in three points per gap.
fn true_peak(samples: &[Stereo]) -> f32 {
    static TAPS: std::sync::LazyLock<[[f32; 12]; 3]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|p| {
            let at = (p + 1) as f32 / 4.0;
            let mut taps = std::array::from_fn(|i| {
                let x = (i as f32 - 5.0 - at) * std::f32::consts::PI;
                (x.sin() / x) * (x / 6.0).sin() / (x / 6.0)
            });
            let sum: f32 = taps.iter().sum();
            taps.iter_mut().for_each(|t| *t /= sum);
            taps
        })
    });
    let between = samples.windows(12).flat_map(|w| {
        TAPS.iter().flat_map(move |t| {
            [0, 1].map(|c| w.iter().zip(t).map(|(s, k)| s[c] * k).sum::<f32>().abs())
        })
    });
    between.fold(sample_peak(samples), f32::max)
}

/// 48 kHz stereo float. Windows converts whatever the device uses.
pub(super) fn float_stereo() -> WAVEFORMATEXTENSIBLE {
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 48_000 * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}

pub(super) unsafe fn take_string(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Lists active devices as `(id, name)`.
pub fn list(kind: Kind) -> Vec<(String, String)> {
    let inner = || -> Result<Vec<_>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let flow = if kind == Kind::Desktop { eRender } else { eCapture };
            let all = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for i in 0..all.GetCount()? {
                let d = all.Item(i)?;
                let key = PROPERTYKEY {
                    fmtid: DEVPKEY_Device_FriendlyName.fmtid,
                    pid: DEVPKEY_Device_FriendlyName.pid,
                };
                let value = d.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
                out.push((take_string(d.GetId()?), take_string(PropVariantToStringAlloc(&value)?)));
            }
            Ok(out)
        }
    };
    inner().unwrap_or_default()
}

fn run(kind: Kind, id: Option<&str>, ring: &Mutex<Ring>, c: &Controls, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = endpoint(&e, kind, id)?;
        let current = take_string(device.GetId()?);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if kind == Kind::Desktop {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &float_stereo().Format, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        c.connected.store(true, Relaxed);

        let mut denoiser = (kind == Kind::Mic).then(Denoiser::new);
        let mut samples: Vec<Stereo> = Vec::with_capacity(4800);
        let mut next_check = Instant::now() + Duration::from_secs(1);
        while !stop.load(Relaxed) {
            // Waking 60 times a second is plenty for the meters and far cheaper than every period.
            std::thread::sleep(Duration::from_millis(15));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut qpc) = (std::ptr::null_mut(), 0, 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
                samples.clear();
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    samples.resize(frames as usize, [0.0; 2]);
                } else {
                    let raw = std::slice::from_raw_parts(data as *const Stereo, frames as usize);
                    samples.extend_from_slice(raw);
                }
                capture.ReleaseBuffer(frames)?;
                let mut pos = to_samples(qpc as i64);
                if let Some(d) = denoiser.as_mut().filter(|_| c.denoise.load(Relaxed)) {
                    pos = d.process(pos, &mut samples);
                }
                let peak = if c.true_peak.load(Relaxed) { true_peak(&samples) } else { sample_peak(&samples) };
                c.raise_peak(peak * c.gain());
                if !samples.is_empty() {
                    ring.lock().write(pos, &samples);
                }
            }
            if Instant::now() >= next_check {
                next_check += Duration::from_secs(1);
                // Follow the default device when the user switches headphones.
                if id.is_none() && take_string(endpoint(&e, kind, None)?.GetId()?) != current {
                    return Ok(());
                }
            }
        }
        client.Stop()
    }
}

/// RNNoise works on mono blocks of 480 samples and answers one block late.
struct Denoiser {
    state: Box<nnnoiseless::DenoiseState<'static>>,
    pending: Vec<f32>,
}

impl Denoiser {
    const BLOCK: usize = nnnoiseless::DenoiseState::FRAME_SIZE;

    fn new() -> Self {
        Self { state: nnnoiseless::DenoiseState::new(), pending: Vec::with_capacity(4800) }
    }

    /// Replaces `samples` with cleaned ones and returns the position of the first.
    fn process(&mut self, pos: i64, samples: &mut Vec<Stereo>) -> i64 {
        let start = pos - self.pending.len() as i64 - Self::BLOCK as i64;
        self.pending.extend(samples.iter().map(|s| (s[0] + s[1]) * 0.5 * 32768.0));
        samples.clear();
        let mut out = [0.0; Self::BLOCK];
        let blocks = self.pending.len() / Self::BLOCK;
        for b in 0..blocks {
            self.state.process_frame(&mut out, &self.pending[b * Self::BLOCK..][..Self::BLOCK]);
            samples.extend(out.iter().map(|s| [s / 32768.0; 2]));
        }
        self.pending.drain(..blocks * Self::BLOCK);
        start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_map_decibels_and_mute() {
        let c = Controls::new(&AudioChannel { gain_db: -20.0, ..Default::default() });
        assert!((c.gain() - 0.1).abs() < 1e-6);
        c.apply(&AudioChannel { gain_db: -60.0, ..Default::default() });
        assert_eq!(c.gain(), 0.0);
        c.apply(&AudioChannel { muted: true, ..Default::default() });
        assert_eq!(c.gain(), 0.0);
        c.raise_peak(0.5);
        c.raise_peak(0.2);
        assert_eq!((c.take_peak(), c.take_peak()), (0.5, 0.0));
    }

    #[test]
    fn push_keys_open_and_close_the_channel() {
        let c = Controls::new(&AudioChannel { talk: Talk::PushToTalk, talk_delay_ms: 30, ..Default::default() });
        assert_eq!(c.gain(), 0.0);
        c.hold(true);
        assert_eq!(c.gain(), 1.0);
        c.hold(false);
        assert_eq!(c.gain(), 1.0, "stays open for the delay");
        std::thread::sleep(Duration::from_millis(45));
        assert_eq!(c.gain(), 0.0);
        c.apply(&AudioChannel { talk: Talk::PushToMute, talk_delay_ms: 0, ..Default::default() });
        assert_eq!(c.gain(), 1.0);
        c.hold(true);
        assert_eq!(c.gain(), 0.0);
        c.apply(&AudioChannel::default());
        assert_eq!(c.gain(), 1.0);
    }

    #[test]
    fn true_peak_sees_between_samples() {
        // A quarter-rate tone sampled 45 degrees off its peaks reads 3 dB low.
        let s: Vec<Stereo> = (0..200)
            .map(|i| [((i as f32 * 0.5 + 0.25) * std::f32::consts::PI).sin(); 2])
            .collect();
        assert!((sample_peak(&s) - 0.707).abs() < 0.01);
        assert!((true_peak(&s) - 1.0).abs() < 0.05, "{}", true_peak(&s));
    }

    #[test]
    fn denoiser_keeps_time_and_removes_fan_noise() {
        let mut d = Denoiser::new();
        let (mut seed, mut low) = (1u32, 0.0f32);
        let (mut next, mut energy_in, mut energy_out) = (None, 0.0, 0.0);
        for i in 0..300i64 {
            let mut s: Vec<Stereo> = (0..441)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    low = low * 0.97 + ((seed >> 16) as f32 / 65536.0 - 0.5) * 0.024;
                    [low; 2]
                })
                .collect();
            let sum = |s: &[Stereo]| s.iter().map(|v| v[0] * v[0]).sum::<f32>();
            let input = sum(&s);
            let at = d.process(i * 441, &mut s);
            if !s.is_empty() {
                assert_eq!(at, next.unwrap_or(at));
                next = Some(at + s.len() as i64);
            }
            if i > 100 {
                energy_in += input;
                energy_out += sum(&s);
            }
        }
        // At least 20 dB quieter.
        assert!(energy_out < energy_in * 0.01, "{energy_out} of {energy_in}");
    }
}
