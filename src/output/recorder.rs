//! Writes a recording on its own thread, so a slow disk never holds up capture.

use super::{Packet, StreamInfo};
use crate::{
    mux::mp4::{Mp4Writer, VideoTrack},
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Seek, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::Relaxed},
        mpsc::{Sender, channel},
    },
    time::{Duration, Instant},
};

enum Msg {
    Packet(Packet),
    Pause(i64),
    Resume(i64),
    Stop(i64),
    Chapter(i64),
}

#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    /// Length of the recording so far, in 100 ns units.
    pub duration: AtomicI64,
    pub done: AtomicBool,
    pub failed: AtomicBool,
}

pub struct Recorder {
    tx: Sender<Msg>,
    pub path: PathBuf,
    pub progress: Arc<Progress>,
}

impl Recorder {
    /// Starts at the first keyframe at or after `from`. An existing file is only replaced when
    /// `replace` is set. `finished` runs once, on the writer thread.
    pub fn start(
        path: PathBuf,
        replace: bool,
        info: StreamInfo,
        from: i64,
        finished: impl FnOnce(io::Result<()>) + Send + 'static,
    ) -> io::Result<Self> {
        // Opening here reports a bad folder right away instead of after the user has played an hour.
        let file = if replace { File::create(&path)? } else { File::create_new(&path)? };
        let (tx, rx) = channel();
        let progress = Arc::new(Progress::default());
        let p = progress.clone();
        std::thread::Builder::new()
            .name("recorder".into())
            .spawn(move || {
                let mut track = Tracks::new(info, from);
                let mut file = Some(file);
                let mut deadline: Option<Instant> = None;
                let mut result = Ok(());
                loop {
                    let msg = match deadline {
                        None => rx.recv().ok(),
                        Some(d) => rx.recv_timeout(d.saturating_duration_since(Instant::now())).ok(),
                    };
                    match msg {
                        None => break,
                        Some(Msg::Packet(packet)) => {
                            if let Err(e) = track.packet(&mut file, packet) {
                                result = Err(e);
                                p.failed.store(true, Relaxed);
                                break;
                            }
                            p.bytes.store(track.writer.as_ref().map_or(0, |w| w.len()), Relaxed);
                            p.duration.store(track.next_video - track.origin, Relaxed);
                        }
                        Some(Msg::Chapter(t)) => track.chapters.push(t),
                        Some(Msg::Pause(t)) => track.end_segment(t),
                        Some(Msg::Resume(t)) => track.resume_from = Some(t),
                        Some(Msg::Stop(t)) => {
                            track.end_segment(t);
                            track.resume_from = None;
                            track.stop = Some(t);
                            deadline = Some(Instant::now() + Duration::from_secs(3));
                        }
                    }
                    if track.complete() {
                        break;
                    }
                }
                // After a write error the file still plays: finished fragments stand on their own.
                let flushed = if result.is_ok() { track.drain_audio(true) } else { Ok(()) };
                track.name_chapters();
                let closed = match track.writer.take() {
                    Some(w) => flushed.and(w.finalize()).and_then(|f| f.sync_all()),
                    None => Err(io::Error::other("No video arrived from the encoder")),
                };
                p.done.store(true, Relaxed);
                finished(result.and(closed));
            })?;
        Ok(Self { tx, path, progress })
    }

    pub fn send(&self, p: Packet) {
        let _ = self.tx.send(Msg::Packet(p));
    }
    pub fn pause(&self, at: i64) {
        let _ = self.tx.send(Msg::Pause(at));
    }
    /// Continues at the first keyframe at or after `at`.
    pub fn resume(&self, at: i64) {
        let _ = self.tx.send(Msg::Resume(at));
    }
    /// Marks this moment in the file.
    pub fn chapter(&self, at: i64) {
        let _ = self.tx.send(Msg::Chapter(at));
    }
    /// Ends the recording at `at`, once audio up to that point has arrived.
    pub fn stop(&self, at: i64) {
        let _ = self.tx.send(Msg::Stop(at));
    }
}

/// A stretch of capture time that ends up in the file, shifted by `offset`.
struct Segment {
    start: i64,
    end: i64,
    offset: i64,
    /// A frame at or past `end` was seen. Whatever is decoded after it may depend on it.
    closed: bool,
}

/// Maps capture time to file time across pauses and feeds the writer.
struct Tracks<W: Write + Seek> {
    info: StreamInfo,
    writer: Option<Mp4Writer<W>>,
    segments: Vec<Segment>,
    resume_from: Option<i64>,
    stop: Option<i64>,
    origin: i64,
    /// File time right after the newest video frame.
    next_video: i64,
    /// File time right after the newest audio frame, per track.
    audio_run: Vec<Option<(i64, i64)>>,
    video_past_stop: bool,
    audio_past_stop: Vec<bool>,
    /// Audio waits here for the picture, which takes longer to encode.
    waiting: VecDeque<(usize, Arc<[u8]>, i64)>,
    newest_video: i64,
    /// Capture times the user marked.
    chapters: Vec<i64>,
}

impl<W: Write + Seek> Tracks<W> {
    fn new(info: StreamInfo, from: i64) -> Self {
        let n = info.audio.len();
        Self {
            info,
            writer: None,
            segments: Vec::new(),
            resume_from: Some(from),
            stop: None,
            origin: 0,
            next_video: 0,
            audio_run: vec![None; n],
            video_past_stop: false,
            audio_past_stop: vec![false; n],
            waiting: VecDeque::new(),
            newest_video: i64::MIN,
            chapters: Vec::new(),
        }
    }

    /// When the next audio frame is due. Counted from the first one, so rounding never adds up.
    fn next_audio(&self, track: usize) -> Option<i64> {
        self.audio_run[track].map(|(start, frames)| start + self.info.audio[track].frames(frames))
    }

    fn end_segment(&mut self, at: i64) {
        if let Some(s) = self.segments.last_mut() {
            s.end = s.end.min(at);
        }
        self.resume_from = None;
    }

    fn complete(&self) -> bool {
        self.stop.is_some() && self.video_past_stop && self.audio_past_stop.iter().all(|a| *a)
    }

    fn packet(&mut self, out: &mut Option<W>, p: Packet) -> io::Result<()> {
        let past = self.stop.is_some_and(|s| p.pts() >= s);
        match p {
            Packet::Video { data, pts, dts, key } => {
                self.video_past_stop |= past;
                self.newest_video = self.newest_video.max(pts);
                let frame = self.info.video.fps.frame_time(1);
                let inside = self.segments.last_mut().is_some_and(|s| {
                    s.closed |= pts >= s.end;
                    !s.closed
                });
                if !inside {
                    if !key || self.resume_from.is_none_or(|from| pts < from) {
                        return self.drain_audio(false);
                    }
                    self.resume_from = None;
                    if self.segments.is_empty() {
                        (self.origin, self.next_video) = (pts, pts);
                    }
                    self.segments.push(Segment { start: pts, end: i64::MAX, offset: self.next_video - pts, closed: false });
                }
                if self.writer.is_none() {
                    let track = VideoTrack::new(&self.info.video, &data)?;
                    let out = out.take().ok_or_else(|| io::Error::other("Output already used"))?;
                    self.writer = Some(Mp4Writer::create(out, track, self.info.audio.clone())?);
                }
                let offset = self.segments.last().unwrap().offset;
                self.next_video = self.next_video.max(pts + offset + frame);
                self.writer.as_mut().unwrap().write_video(&data, pts + offset, dts + offset, key)?;
                self.drain_audio(false)
            }
            Packet::Audio { track, data, pts } => {
                self.audio_past_stop[track] |= past;
                self.waiting.push_back((track, data, pts));
                self.drain_audio(false)
            }
        }
    }

    /// Writes the audio that the picture has caught up with, or all of it.
    fn drain_audio(&mut self, all: bool) -> io::Result<()> {
        while let Some((track, data, pts)) = self.waiting.pop_front_if(|(track, _, pts)| {
            all || self.video_past_stop || *pts + self.info.audio[*track].frames(1) <= self.newest_video
        }) {
            let length = self.info.audio[track].frames(1);
            let due = self.next_audio(track);
            let Some(w) = &mut self.writer else { continue };
            let Some(s) = self.segments.iter().find(|s| pts + length > s.start && pts < s.end) else { continue };
            let mut at = pts + s.offset;
            let mut run = (at, 1);
            if let Some(next) = due {
                // Pauses rarely fall on audio frame borders. Keep frames back to back, letting
                // the error stay under half a frame.
                if at < next - length / 2 {
                    continue;
                }
                if at < next + length {
                    at = next;
                    run = self.audio_run[track].map_or(run, |(start, n)| (start, n + 1));
                }
            }
            self.audio_run[track] = Some(run);
            w.write_audio(track, &data, at)?;
        }
        Ok(())
    }

    /// Turns marked moments into chapters. Players expect the first one at the very start.
    fn name_chapters(&mut self) {
        let Some(w) = &mut self.writer else { return };
        let times: Vec<i64> = self
            .chapters
            .iter()
            .filter_map(|t| self.segments.iter().rfind(|s| s.start <= *t).map(|s| (*t).min(s.end) + s.offset))
            .collect();
        if !times.is_empty() {
            w.add_chapter(self.origin, "Start".into());
        }
        for (i, t) in times.into_iter().enumerate() {
            w.add_chapter(t, format!("Marker {}", i + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::to_ticks;
    use crate::{model::VideoSettings, mux::mp4::AudioTrack};
    use std::io::Cursor;

    fn tracks() -> Tracks<Cursor<Vec<u8>>> {
        let audio = vec![AudioTrack { name: "Mix".into(), bitrate: 192_000, rate: 48_000 }];
        Tracks::new(StreamInfo { video: VideoSettings::default(), audio }, 0)
    }

    fn feed(t: &mut Tracks<Cursor<Vec<u8>>>, out: &mut Option<Cursor<Vec<u8>>>, seconds: std::ops::Range<i64>) {
        let fps = crate::model::Fps::new(60, 1);
        for i in seconds.start * 60..seconds.end * 60 {
            let data = Arc::new(vec![0, 0, 1, 0x67, 100, 0, 51, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65, 1]);
            let pts = fps.frame_time(i as u64);
            t.packet(out, Packet::Video { data, pts, dts: pts, key: i % 30 == 0 }).unwrap();
        }
        for i in seconds.start * 48_000 / 1024..seconds.end * 48_000 / 1024 {
            t.packet(out, Packet::Audio { track: 0, data: [1u8, 2][..].into(), pts: to_ticks(i * 1024) }).unwrap();
        }
    }

    #[test]
    fn pause_leaves_no_gap_and_keeps_audio_aligned() {
        let (mut t, mut out) = (tracks(), Some(Cursor::new(Vec::new())));
        feed(&mut t, &mut out, 0..3);
        t.end_segment(20_000_000);
        // Frames captured while paused are dropped.
        let before = t.next_video;
        feed(&mut t, &mut out, 3..5);
        assert_eq!(t.next_video, before);
        t.resume_from = Some(52_000_000);
        feed(&mut t, &mut out, 5..8);
        // Resumed at the keyframe at 5.5 s.
        let s = t.segments.last().unwrap();
        assert_eq!(s.start, 55_000_000);
        let video = t.next_video - t.origin;
        let audio = t.next_audio(0).unwrap() - t.origin;
        assert!((video - before - 25_000_000).abs() < 10);
        assert!((video - audio).abs() < 2 * to_ticks(1024), "{video} vs {audio}");
    }

    #[test]
    fn starts_on_a_keyframe_and_stops_when_audio_caught_up() {
        let (mut t, mut out) = (tracks(), Some(Cursor::new(Vec::new())));
        t.resume_from = Some(1_000_000);
        feed(&mut t, &mut out, 0..1);
        assert_eq!(t.origin, 5_000_000);
        t.end_segment(10_000_000);
        t.stop = Some(10_000_000);
        assert!(!t.complete());
        feed(&mut t, &mut out, 1..2);
        assert!(t.complete());
        assert!((t.next_video - 10_000_000).abs() < 10);
    }

    #[test]
    fn sound_that_beats_the_first_picture_is_kept() {
        let (mut t, mut out) = (tracks(), Some(Cursor::new(Vec::new())));
        for i in 0..20 {
            let p = Packet::Audio { track: 0, data: [1u8, 2][..].into(), pts: to_ticks(i * 1024) };
            t.packet(&mut out, p).unwrap();
        }
        feed(&mut t, &mut out, 0..0);
        assert!(t.next_audio(0).is_none());
        let data = Arc::new(vec![0, 0, 1, 0x67, 100, 0, 51, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65, 1]);
        for i in 0..20u64 {
            let pts = crate::model::Fps::new(60, 1).frame_time(i);
            t.packet(&mut out, Packet::Video { data: data.clone(), pts, dts: pts - 333_333, key: i == 0 }).unwrap();
        }
        assert_eq!(t.next_audio(0), Some(to_ticks(14 * 1024)));
    }

    #[test]
    fn existing_files_are_never_replaced() {
        let p = std::env::temp_dir().join(format!("kestrel-keep-{}.mp4", std::process::id()));
        std::fs::write(&p, "mine").unwrap();
        let info = StreamInfo { video: VideoSettings::default(), audio: vec![] };
        assert!(Recorder::start(p.clone(), false, info, 0, |_| {}).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "mine");
        std::fs::remove_file(p).unwrap();
    }
}
