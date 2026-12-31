//! Keeps a stretch of encoded video in memory. Nothing touches the disk until a save.

use super::{Packet, StreamInfo};
use crate::{
    model::{ReplaySettings, WhenFull},
    mux::mp4::{Mp4Writer, VideoTrack},
};
use std::{collections::VecDeque, fs::File, io, path::Path};

pub struct ReplayBuffer {
    info: StreamInfo,
    length: i64,
    max_bytes: usize,
    when_full: WhenFull,
    /// The next keyframe is where the buffer begins again. Until it comes, the old part stays.
    starting_over: bool,
    want_key: bool,
    /// Always begins with a keyframe.
    video: VecDeque<Packet>,
    audio: VecDeque<Packet>,
    bytes: usize,
}

impl ReplayBuffer {
    pub fn new(info: StreamInfo, s: &ReplaySettings) -> Self {
        Self {
            info,
            length: s.seconds as i64 * 10_000_000,
            max_bytes: s.max_mb as usize * 1024 * 1024,
            when_full: s.when_full,
            starting_over: false,
            want_key: true,
            video: VecDeque::new(),
            audio: VecDeque::new(),
            bytes: 0,
        }
    }

    pub fn push(&mut self, p: Packet) {
        if self.starting_over && matches!(p, Packet::Video { key: true, .. }) {
            self.empty();
        }
        match &p {
            Packet::Video { key: false, .. } if self.video.is_empty() => return,
            Packet::Audio { .. } if self.video.is_empty() => return,
            _ => {}
        }
        self.bytes += p.len();
        match &p {
            Packet::Video { .. } => self.video.push_back(p),
            Packet::Audio { .. } => self.audio.push_back(p),
        }
        match self.when_full {
            WhenFull::KeepLatest => self.trim(),
            // One frame early, so the frame that completes the length begins the next round.
            WhenFull::StartOver if !self.starting_over && self.full() => {
                self.starting_over = true;
                self.want_key = true;
            }
            WhenFull::StartOver => {}
        }
    }

    fn full(&self) -> bool {
        // Frame times are rounded, hence the few ticks on top.
        self.duration() + self.info.video.fps.frame_time(1) + 10 >= self.length || self.bytes >= self.max_bytes
    }

    fn empty(&mut self) {
        self.video.clear();
        self.audio.clear();
        (self.bytes, self.starting_over) = (0, false);
    }

    /// Forgets everything and begins again from now.
    pub fn clear(&mut self) {
        self.empty();
        self.want_key = true;
    }

    /// Whether the encoder should make a keyframe, so the buffer can begin right away. True once.
    pub fn wants_key(&mut self) -> bool {
        std::mem::take(&mut self.want_key)
    }

    fn trim(&mut self) {
        let Some(newest) = self.video.back().map(Packet::pts) else { return };
        // Drop whole groups of pictures, since playback can only begin on a keyframe.
        while let Some(next_key) = self.video.iter().skip(1).position(|p| matches!(p, Packet::Video { key: true, .. })) {
            let next_key = next_key + 1;
            let long_enough = newest - self.video[next_key].pts() >= self.length;
            if !long_enough && self.bytes <= self.max_bytes {
                break;
            }
            self.bytes -= self.video.drain(..next_key).map(|p| p.len()).sum::<usize>();
            let start = self.video[0].pts();
            let ended = |p: &Packet| matches!(p, Packet::Audio { track, pts, .. } if pts + self.info.audio[*track].frames(1) <= start);
            while self.audio.front().is_some_and(ended) {
                self.bytes -= self.audio.pop_front().unwrap().len();
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Buffered time in 100 ns units.
    pub fn duration(&self) -> i64 {
        match (self.video.front(), self.video.back()) {
            (Some(a), Some(b)) => b.pts() - a.pts(),
            _ => 0,
        }
    }

    /// Copies out what is buffered now. Packets are shared, so this is quick and takes no extra memory.
    pub fn snapshot(&self) -> Option<Clip> {
        if self.video.is_empty() {
            return None;
        }
        Some(Clip { info: self.info.clone(), video: self.video.clone(), audio: self.audio.clone() })
    }
}

pub struct Clip {
    info: StreamInfo,
    video: VecDeque<Packet>,
    audio: VecDeque<Packet>,
}

impl Clip {
    /// With B-frames, the newest frame can arrive before some that are shown earlier. Leaves such
    /// a group out, so the clip does not end on a jump.
    fn drop_unfinished(&mut self, frame: i64) {
        // The last frame shown later than everything before it, and what was newest until then.
        let (mut newest, mut last) = (i64::MIN, (0, i64::MIN));
        for (i, p) in self.video.iter().enumerate() {
            if p.pts() > newest {
                last = (i, newest);
                newest = p.pts();
            }
        }
        let (at, before) = last;
        let have = (self.video.len() - at) as i64;
        if at > 0 && (newest - before + frame / 2) / frame > have {
            self.video.truncate(at);
        }
    }

    /// Saves the clip. An older file of that name is replaced only once the new one is complete.
    pub fn save(self, path: &Path, replace: bool) -> io::Result<()> {
        if !replace {
            return self.write(File::create_new(path)?);
        }
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{}.tmp", crate::engine::clock::now()));
        let tmp = path.with_file_name(name);
        let done = self.write(File::create_new(&tmp)?).and_then(|_| std::fs::rename(&tmp, path));
        if done.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        done
    }

    fn write(mut self, file: File) -> io::Result<()> {
        self.drop_unfinished(self.info.video.fps.frame_time(1));
        let Some(Packet::Video { data, .. }) = self.video.front() else {
            return Err(io::Error::other("The replay buffer is empty"));
        };
        let track = VideoTrack::new(&self.info.video, data)?;
        let mut w = Mp4Writer::create(file, track, self.info.audio.clone())?;
        let mut audio = self.audio.into_iter().peekable();
        for p in self.video {
            let Packet::Video { data, pts, dts, key } = p else { continue };
            w.write_video(&data, pts, dts, key)?;
            while let Some(Packet::Audio { track, data, pts }) = audio.next_if(|a| a.pts() <= pts) {
                w.write_audio(track, &data, pts)?;
            }
        }
        w.finalize()?.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::to_ticks;
    use crate::{model::Fps, mux::mp4::AudioTrack};
    use std::sync::Arc;

    fn buffer(seconds: u32, max_mb: u32) -> ReplayBuffer {
        with(ReplaySettings { seconds, max_mb, when_full: WhenFull::KeepLatest, ..Default::default() })
    }

    fn with(settings: ReplaySettings) -> ReplayBuffer {
        let audio = vec![AudioTrack { name: "Mix".into(), bitrate: 192_000, rate: 48_000 }];
        ReplayBuffer::new(StreamInfo { video: Default::default(), audio }, &settings)
    }

    /// One frame and its sound, at 60 frames a second.
    fn frame(b: &mut ReplayBuffer, i: u64, key: bool) {
        let pts = Fps::new(60, 1).frame_time(i);
        b.push(Packet::Video { data: Arc::new(vec![1; 1000]), pts, dts: pts, key });
        b.push(Packet::Audio { track: 0, data: [0u8; 100][..].into(), pts });
    }

    #[test]
    fn starts_over_each_time_the_length_is_reached() {
        let mut b = with(ReplaySettings { seconds: 10, ..Default::default() });
        let (mut restarts, mut before) = (Vec::new(), 0);
        for i in 0..60 * 35 {
            frame(&mut b, i, i % 120 == 0);
            if b.duration() < before {
                restarts.push(i / 60);
                assert_eq!((b.video.len(), b.audio.len(), b.bytes()), (1, 1, 1100), "nothing old is left");
            }
            before = b.duration();
            assert!(before < 100_000_000, "never longer than asked: {before}");
        }
        assert_eq!(restarts, [10, 20, 30]);
    }

    #[test]
    fn asks_for_a_keyframe_instead_of_waiting_for_one() {
        let mut b = with(ReplaySettings { seconds: 10, ..Default::default() });
        assert!(b.wants_key(), "to begin at once");
        assert!(!b.wants_key(), "once is enough");
        frame(&mut b, 0, true);
        let mut asked = Vec::new();
        for i in 1..=605 {
            // The encoder takes a few frames to deliver it.
            frame(&mut b, i, asked.first().is_some_and(|a| a + 3 == i));
            if b.wants_key() {
                asked.push(i);
            }
        }
        assert_eq!(asked, [599]);
        assert_eq!(b.video.len(), 4, "went on from the frame that was asked for");
    }

    #[test]
    fn starts_over_after_a_save() {
        let mut b = buffer(10, 512);
        (0..300).for_each(|i| frame(&mut b, i, i % 120 == 0));
        let clip = b.snapshot().unwrap();
        b.clear();
        assert_eq!((b.duration(), b.bytes()), (0, 0));
        assert!(b.snapshot().is_none() && b.wants_key());
        assert_eq!(clip.video.len(), 300, "the clip keeps its frames");
        frame(&mut b, 300, false);
        assert_eq!(b.bytes(), 0, "nothing can begin without a keyframe");
        frame(&mut b, 301, true);
        frame(&mut b, 302, false);
        assert_eq!(b.video[0].pts(), Fps::new(60, 1).frame_time(301), "no old frame returns");
    }

    #[test]
    fn starts_over_when_memory_runs_out() {
        let mut b = with(ReplaySettings { seconds: 600, max_mb: 64, ..Default::default() });
        fill(&mut b, 60 * 120, 100_000);
        assert!(b.bytes() <= 66 * 1024 * 1024 && b.duration() < 130_000_000, "{} {}", b.bytes(), b.duration());
    }

    fn fill(b: &mut ReplayBuffer, frames: u64, size: usize) {
        for i in 0..frames {
            let pts = Fps::new(60, 1).frame_time(i);
            // Starts mid-group, as when the buffer joins a running encoder.
            b.push(Packet::Video { data: Arc::new(vec![1; size]), pts, dts: pts, key: i % 120 == 60 });
            b.push(Packet::Audio { track: 0, data: [0u8; 100][..].into(), pts });
        }
    }

    #[test]
    fn keeps_the_requested_time_from_a_keyframe() {
        let mut b = buffer(10, 512);
        fill(&mut b, 60 * 60, 1000);
        assert!(matches!(b.video[0], Packet::Video { key: true, .. }));
        let s = b.duration() as f64 / 1e7;
        assert!((10.0..12.1).contains(&s), "{s}");
        assert!(b.audio[0].pts() + to_ticks(1024) > b.video[0].pts());
        let actual: usize = b.video.iter().chain(&b.audio).map(|p| p.len()).sum();
        assert_eq!(b.bytes(), actual);
    }

    #[test]
    fn replaces_an_older_replay_only_when_asked() {
        let dir = std::env::temp_dir().join(format!("kestrel-replay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Replay.mp4");
        std::fs::write(&path, b"old").unwrap();
        let clip = || {
            let mut b = buffer(10, 512);
            let data = Arc::new(vec![0, 0, 1, 0x67, 100, 0, 51, 0, 0, 1, 0x68, 1, 0, 0, 1, 0x65, 1]);
            for i in 0..10 {
                let pts = Fps::new(60, 1).frame_time(i);
                b.push(Packet::Video { data: data.clone(), pts, dts: pts, key: i == 0 });
            }
            b.snapshot().unwrap()
        };
        assert!(clip().save(&path, false).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        // A clip that cannot be written leaves the old file alone too.
        let mut broken = clip();
        broken.video.clear();
        assert!(broken.save(&path, true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no leftovers");
        let made = clip().save(&path, true);
        assert!(made.is_ok(), "{made:?}");
        assert_eq!(&std::fs::read(&path).unwrap()[4..8], b"ftyp");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_clip_never_ends_inside_a_group() {
        let frame = Fps::new(60, 1).frame_time(1);
        let order = [0, 3, 1, 2, 6, 4, 5];
        for (n, left) in [(7, 7), (6, 4), (5, 4), (4, 4), (3, 1), (2, 1), (1, 1)] {
            let mut b = buffer(10, 512);
            for (i, pts) in order.iter().take(n).enumerate() {
                let (pts, dts) = (pts * frame, (i as i64 - 2) * frame);
                b.push(Packet::Video { data: Arc::new(vec![1]), pts, dts, key: i == 0 });
            }
            let mut clip = b.snapshot().unwrap();
            clip.drop_unfinished(frame);
            assert_eq!(clip.video.len(), left, "{n} frames");
        }
    }

    #[test]
    fn memory_limit_wins_over_length() {
        let mut b = buffer(600, 64);
        fill(&mut b, 60 * 120, 100_000);
        // At most one group of pictures over the limit is impossible: trimming runs on every push.
        assert!(b.bytes() <= 64 * 1024 * 1024, "{}", b.bytes());
        assert!(b.duration() > 50_000_000);
    }
}
