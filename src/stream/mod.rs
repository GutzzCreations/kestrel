//! Live streaming. A thread of its own takes encoded packets and keeps the connection going.

mod amf;
pub mod rtmp;
pub mod secret;
#[cfg(test)]
pub mod server;

use crate::{
    encode::bitstream::{ParameterSets, is_disposable, to_length_prefixed},
    engine::clock,
    model::{Codec, VideoSettings},
    mux::mp4::AudioTrack,
    output::Packet,
};
use amf::Value;
use parking_lot::{Condvar, Mutex};
use rtmp::{AUDIO, DATA, Error, Network, Publisher, VIDEO};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

const SECOND: i64 = 10_000_000;
/// Behind by this much, frames nothing else depends on are left out.
const LATE: i64 = 7 * SECOND / 10;
/// Behind by this much, everything up to the next keyframe is.
const TOO_LATE: i64 = 13 * SECOND / 10;
/// Sound and picture wait this long for each other, so they go out in order.
const PAIRING: i64 = SECOND / 2;

#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub key: String,
    pub network: Network,
    pub video: VideoSettings,
    pub audio: Option<AudioTrack>,
    /// Holds everything back by this much, in 100 ns units.
    pub delay: i64,
    /// How often to try again after losing the connection, and how long to wait in between.
    pub retries: u32,
    pub retry_wait: Duration,
    /// Lowers the bitrate when the connection cannot keep up.
    pub adapt: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Connecting,
    Live,
    /// Lost the connection. Counts attempts, and when the next one comes.
    Waiting(u32, Instant),
    /// Over, with the reason if nobody asked for it.
    Ended(Option<String>),
}

#[derive(Default)]
pub struct Progress {
    pub status: Mutex<Status>,
    pub bytes: AtomicU64,
    pub sent: AtomicU64,
    /// Frames left out because the connection was too slow.
    pub dropped: AtomicU64,
    /// How far sending lags behind, in milliseconds.
    pub behind: AtomicU32,
    /// Bitrate the connection can take, or 0 for the one in the settings.
    pub kbps: AtomicU32,
    /// The next frame has to be a keyframe.
    pub want_key: AtomicBool,
}

#[derive(Default)]
struct Queue {
    video: VecDeque<Packet>,
    audio: VecDeque<Packet>,
    live: bool,
    /// Skips video until a keyframe comes.
    skipping: bool,
    /// Send what is there, then end.
    stopping: bool,
    /// End at once.
    abandoned: bool,
}

struct Inner {
    config: Config,
    queue: Mutex<Queue>,
    news: Condvar,
    progress: Arc<Progress>,
}

pub struct Streamer {
    inner: Arc<Inner>,
    pub progress: Arc<Progress>,
}

/// When a packet has to be decoded, which is the order they are sent in.
fn time(p: &Packet) -> i64 {
    match p {
        Packet::Video { dts, .. } => *dts,
        Packet::Audio { pts, .. } => *pts,
    }
}

fn is_key(p: &Packet) -> bool {
    matches!(p, Packet::Video { key: true, .. })
}

impl Streamer {
    pub fn start(config: Config) -> Self {
        let progress = Arc::new(Progress::default());
        let queue = Mutex::new(Queue { skipping: true, ..Default::default() });
        let inner = Arc::new(Inner { config, queue, news: Condvar::new(), progress: progress.clone() });
        let i = inner.clone();
        std::thread::Builder::new().name("stream".into()).spawn(move || i.run()).expect("spawn stream thread");
        Self { inner, progress }
    }

    pub fn push(&self, p: Packet) {
        self.inner.push(p);
    }

    /// Ends the stream once everything is sent. Asked again, or with `now`, it ends right away.
    pub fn stop(&self, now: bool) {
        let mut q = self.inner.queue.lock();
        q.abandoned |= now || q.stopping;
        q.stopping = true;
        self.inner.news.notify_one();
    }

    pub fn is_stopping(&self) -> bool {
        self.inner.queue.lock().stopping
    }

    pub fn ended(&self) -> bool {
        matches!(*self.progress.status.lock(), Status::Ended(_))
    }
}

impl Drop for Streamer {
    fn drop(&mut self) {
        self.stop(true);
    }
}

impl Inner {
    fn push(&self, p: Packet) {
        let mut q = self.queue.lock();
        if q.stopping {
            return;
        }
        let now = time(&p);
        match p {
            Packet::Audio { .. } => q.audio.push_back(p),
            Packet::Video { .. } => {
                if q.skipping && !is_key(&p) {
                    self.progress.dropped.fetch_add(q.live as u64, Relaxed);
                    return;
                }
                q.skipping = false;
                q.video.push_back(p);
            }
        }
        let delay = self.config.delay;
        if !q.live {
            // Nothing leaves yet, so only what is still to come after a connection matters.
            while q.audio.front().is_some_and(|a| time(a) < now - delay - SECOND) {
                q.audio.pop_front();
            }
            while q.video.front().is_some_and(|v| time(v) < now - delay - SECOND) {
                q.video.pop_front();
            }
            return;
        }
        let late = q.video.front().map_or(0, |v| now - time(v) - delay);
        self.progress.behind.store((late.max(0) / 10_000) as u32, Relaxed);
        if late > TOO_LATE {
            // Goes on from the newest keyframe, or asks for one.
            let before = q.video.len();
            match q.video.iter().rposition(is_key).filter(|i| *i > 0) {
                Some(i) => drop(q.video.drain(..i)),
                None => {
                    q.video.clear();
                    q.skipping = true;
                    self.progress.want_key.store(true, Relaxed);
                }
            }
            self.progress.dropped.fetch_add((before - q.video.len()) as u64, Relaxed);
        } else if late > LATE {
            let codec = self.config.video.codec;
            let before = q.video.len();
            q.video.retain(|v| !matches!(v, Packet::Video { data, .. } if is_disposable(codec, data)));
            self.progress.dropped.fetch_add((before - q.video.len()) as u64, Relaxed);
        }
        self.news.notify_one();
    }

    fn set(&self, s: Status) {
        *self.progress.status.lock() = s;
    }

    fn run(&self) {
        let (mut attempt, mut was_live) = (0, false);
        let end = loop {
            let c = &self.config;
            let begun = Instant::now();
            let result = Publisher::connect(&c.url, &c.key, c.network, c.video.codec == Codec::Hevc).and_then(|mut p| {
                // The user may have changed their mind while the server took its time.
                if !self.queue.lock().stopping {
                    was_live = true;
                    self.set(Status::Live);
                    self.transmit(&mut p)?;
                }
                p.close();
                Ok(())
            });
            let mut q = self.queue.lock();
            q.live = false;
            let Err(e) = result else { break None };
            if q.stopping {
                break None;
            }
            if begun.elapsed() > Duration::from_secs(30) {
                attempt = 0;
            }
            attempt += 1;
            // A service may turn a returning stream down until it has noticed the old one is gone.
            if attempt > c.retries || !e.is_temporary() && !was_live {
                break Some(e.to_string());
            }
            let wait = c.retry_wait * 2u32.pow((attempt - 1).min(4));
            let next = Instant::now() + wait.min(Duration::from_secs(60));
            self.set(Status::Waiting(attempt, next));
            while !q.stopping && !self.news.wait_until(&mut q, next).timed_out() {}
            if q.stopping {
                break None;
            }
            drop(q);
            self.set(Status::Connecting);
        };
        let mut q = self.queue.lock();
        q.stopping = true;
        q.video.clear();
        q.audio.clear();
        self.set(Status::Ended(end));
    }

    /// Sends until told to stop or something breaks.
    fn transmit(&self, p: &mut Publisher) -> Result<(), Error> {
        let c = &self.config;
        p.send(DATA, 0, &self.about())?;
        {
            // Begins with the first keyframe that is still due.
            let mut q = self.queue.lock();
            let due = clock::now() - c.delay - SECOND / 5;
            let first = q.video.iter().position(|v| is_key(v) && time(v) >= due).unwrap_or(q.video.len());
            q.video.drain(..first);
            if q.video.is_empty() {
                q.skipping = true;
                self.progress.want_key.store(true, Relaxed);
            }
            q.live = true;
        }
        let mut base = None;
        let mut headers = Vec::new();
        let mut pace = Pace::new(c.video.bitrate_kbps());
        let mut heard = Instant::now();
        loop {
            if heard.elapsed() > Duration::from_millis(100) {
                heard = Instant::now();
                p.listen()?;
                if c.adapt
                    && let Some(kbps) = pace.check(self.progress.behind.load(Relaxed), self.progress.bytes.load(Relaxed))
                {
                    self.progress.kbps.store(kbps, Relaxed);
                }
            }
            let next = {
                let mut q = self.queue.lock();
                if q.abandoned {
                    return Ok(());
                }
                match self.take(&mut q) {
                    Some(n) => n,
                    None if q.stopping && q.video.is_empty() => return Ok(()),
                    None => {
                        self.news.wait_for(&mut q, Duration::from_millis(if c.delay > 0 { 5 } else { 50 }));
                        continue;
                    }
                }
            };
            let bytes = match next {
                Packet::Video { data, pts, dts, key } => {
                    let start = *base.get_or_insert(dts);
                    if key && let Some(sets) = ParameterSets::find(c.video.codec, &data) {
                        let record = sets.config_record(c.video.codec);
                        if record != headers {
                            p.send(VIDEO, millis(dts - start), &video_tag(c.video.codec, true, None, &record))?;
                            if let Some(a) = c.audio.as_ref().filter(|_| headers.is_empty()) {
                                p.send(AUDIO, 0, &[&[0xaf, 0][..], &a.config()].concat())?;
                            }
                            headers = record;
                        }
                    }
                    let shift = (pts - start + 5000) / 10_000 - (dts - start + 5000) / 10_000;
                    let tag = video_tag(c.video.codec, key, Some(shift as i32), &to_length_prefixed(c.video.codec, &data));
                    p.send(VIDEO, millis(dts - start), &tag)?;
                    self.progress.sent.fetch_add(1, Relaxed);
                    tag.len()
                }
                Packet::Audio { data, pts, .. } => match base {
                    Some(start) if pts >= start => {
                        p.send(AUDIO, millis(pts - start), &[&[0xaf, 1][..], &data].concat())?;
                        data.len() + 2
                    }
                    _ => 0,
                },
            };
            self.progress.bytes.fetch_add(bytes as u64, Relaxed);
        }
    }

    /// The next packet to send, if it is time.
    fn take(&self, q: &mut Queue) -> Option<Packet> {
        let now = clock::now() - self.config.delay;
        let old = |t: i64| q.stopping || now - t > PAIRING;
        let audio_first = match (q.video.front().map(time), q.audio.front().map(time)) {
            (Some(v), Some(a)) => a <= v,
            (Some(v), None) if self.config.audio.is_none() || old(v) => false,
            (None, Some(a)) if old(a) => true,
            _ => return None,
        };
        let from = if audio_first { &mut q.audio } else { &mut q.video };
        from.pop_front_if(|p| self.config.delay == 0 || time(p) <= now)
    }

    fn about(&self) -> Vec<u8> {
        let v = &self.config.video;
        let number = |n: f64| Value::Number(n);
        let codec = if v.codec == Codec::Hevc { u32::from_be_bytes(*b"hvc1") as f64 } else { 7.0 };
        let mut o = vec![
            ("duration", number(0.0)),
            ("width", number(v.width as f64)),
            ("height", number(v.height as f64)),
            ("videocodecid", number(codec)),
            ("videodatarate", number(v.bitrate_kbps() as f64)),
            ("framerate", number(v.fps.as_f64())),
        ];
        if let Some(a) = &self.config.audio {
            o.extend([
                ("audiocodecid", number(10.0)),
                ("audiodatarate", number((a.bitrate / 1000) as f64)),
                ("audiosamplerate", number(a.rate as f64)),
                ("audiosamplesize", number(16.0)),
                ("audiochannels", number(2.0)),
                ("stereo", Value::Bool(true)),
            ]);
        }
        o.push(("encoder", "Kestrel".into()));
        amf::encode(&["@setDataFrame".into(), "onMetaData".into(), amf::object(o)])
    }
}

/// Rounded, and never going backwards for growing times.
fn millis(ticks: i64) -> u32 {
    ((ticks.max(0) + 5000) / 10_000) as u32
}

/// The body of a video message: a header, or a picture shown `shift` ms after it is decoded.
fn video_tag(codec: Codec, key: bool, shift: Option<i32>, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(data.len() + 8);
    let kind = if key { 0x10 } else { 0x20 };
    match codec {
        Codec::H264 => b.extend([kind | 7, shift.is_some() as u8]),
        Codec::Hevc => {
            b.push(0x80 | kind | shift.is_some() as u8);
            b.extend(b"hvc1");
        }
    }
    match (codec, shift) {
        (Codec::Hevc, None) => {}
        (_, s) => b.extend(&s.unwrap_or(0).to_be_bytes()[1..]),
    }
    b.extend_from_slice(data);
    b
}

/// Finds a bitrate the connection can take.
struct Pace {
    full: u32,
    now: u32,
    since: Instant,
    bytes: u64,
    good: Option<Instant>,
}

impl Pace {
    fn new(full: u32) -> Self {
        Self { full, now: full, since: Instant::now(), bytes: 0, good: None }
    }

    /// Returns a new bitrate when it should change.
    fn check(&mut self, behind_ms: u32, bytes: u64) -> Option<u32> {
        let time = self.since.elapsed();
        if self.bytes == 0 {
            self.bytes = bytes;
        }
        if behind_ms > 400 && time > Duration::from_secs(2) {
            // What got through is what fits. A little less lets it catch up.
            let through = ((bytes - self.bytes) as f64 * 8.0 / 1000.0 / time.as_secs_f64()) as u32;
            let next = (through * 85 / 100).min(self.now * 75 / 100).max((self.full / 8).max(400));
            (self.since, self.bytes, self.good) = (Instant::now(), bytes, None);
            return (next < self.now).then(|| {
                self.now = next;
                next
            });
        }
        if behind_ms > 150 {
            self.good = None;
            return None;
        }
        let good = *self.good.get_or_insert_with(Instant::now);
        if self.now < self.full && good.elapsed() > Duration::from_secs(15) {
            self.now = (self.now * 120 / 100).min(self.full);
            (self.since, self.bytes, self.good) = (Instant::now(), bytes, None);
            return Some(self.now);
        }
        if time > Duration::from_secs(5) {
            (self.since, self.bytes) = (Instant::now(), bytes);
        }
        None
    }
}

#[cfg(test)]
mod tests;
