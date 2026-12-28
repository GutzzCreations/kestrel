//! Crash-safe MP4 writer.
//!
//! While recording, the file is a fragmented MP4: a header followed by self-contained one-second
//! fragments, so losing power costs at most the last fragment. `finalize` appends a regular index
//! and turns everything before it into one `mdat`, leaving an ordinary MP4 that every editor
//! reads. No media data is rewritten.

use super::boxes::Boxes;
use crate::{
    encode::bitstream::{ParameterSets, to_length_prefixed},
    model::{Codec, ColorSpace, Fps, VideoSettings},
};
use std::io::{self, Seek, SeekFrom, Write};

/// 100 ns units per second, the time base of every timestamp passed in.
const TICKS: i128 = 10_000_000;
const MOVIE_SCALE: u32 = 10_000;
const FRAGMENT: i64 = 10_000_000;

#[derive(Clone, Debug)]
pub struct VideoTrack {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: Fps,
    pub color_space: ColorSpace,
    pub full_range: bool,
    /// The brightest an HDR picture gets, in nits.
    pub peak: u32,
    pub params: ParameterSets,
}

impl VideoTrack {
    /// Describes a stream made with these settings, given its first keyframe.
    pub fn new(v: &VideoSettings, keyframe: &[u8]) -> io::Result<Self> {
        let params = ParameterSets::find(v.codec, keyframe)
            .ok_or_else(|| io::Error::other("The encoder sent no stream header"))?;
        let (color_space, full_range) = (v.color_space, v.full_range);
        let peak = v.hdr_peak;
        Ok(Self { codec: v.codec, width: v.width, height: v.height, fps: v.fps, color_space, full_range, peak, params })
    }
}

#[derive(Clone, Debug)]
pub struct AudioTrack {
    pub name: String,
    pub bitrate: u32,
    /// Samples per second: 44100 or 48000.
    pub rate: u32,
}

impl AudioTrack {
    /// How long `n` AAC frames last, in 100 ns units.
    pub fn frames(&self, n: i64) -> i64 {
        crate::audio::duration(n * crate::audio::aac::FRAME as i64, self.rate)
    }

    /// What a decoder needs to know: AAC-LC, the rate, stereo.
    pub fn config(&self) -> [u8; 2] {
        if self.rate == 44_100 { [0x12, 0x10] } else { [0x11, 0x90] }
    }
}

struct Pending {
    data: Vec<u8>,
    pts: i64,
    dts: i64,
    key: bool,
}

struct Sample {
    size: u32,
    duration: u32,
    /// Display time minus decode time, counted so that the first sample has zero. Frames shown
    /// before their neighbors are negative. Windows players ignore a start offset in the edit
    /// list, so the times themselves have to be right.
    offset: i32,
    key: bool,
}

struct Chunk {
    offset: u64,
    samples: u32,
}

struct Track {
    scale: u32,
    default_duration: u32,
    /// Start of the track on the movie timeline, in 100 ns units.
    start: Option<i64>,
    /// Time between decoding the first sample and showing it, in 100 ns units.
    lead: i64,
    /// Newest sample. Its duration is only known when the next one arrives.
    held: Option<Pending>,
    /// Samples ready for the next fragment.
    ready: Vec<Sample>,
    ready_data: Vec<u8>,
    /// Decode time of the first ready sample, in `scale` units from the track start.
    ready_time: u64,
    end_time: u64,
    /// Complete history, for the final index.
    samples: Vec<Sample>,
    chunks: Vec<Chunk>,
}

impl Track {
    fn new(scale: u32, default_duration: u32) -> Self {
        Self {
            scale,
            default_duration,
            start: None,
            lead: 0,
            held: None,
            ready: Vec::new(),
            ready_data: Vec::new(),
            ready_time: 0,
            end_time: 0,
            samples: Vec::new(),
            chunks: Vec::new(),
        }
    }

    fn units(&self, ticks: i64) -> u64 {
        ((ticks.max(0) as i128 * self.scale as i128 + TICKS / 2) / TICKS) as u64
    }

    fn push(&mut self, next: Pending) {
        if self.start.is_none() {
            (self.start, self.lead) = (Some(next.pts), next.pts - next.dts);
        }
        let time = self.units(next.dts - self.decode_start());
        self.release(time);
        self.held = Some(next);
    }

    /// Decode time of the first sample.
    fn decode_start(&self) -> i64 {
        self.start.unwrap_or(0) - self.lead
    }

    /// Moves the held sample to `ready`, ending at `until`.
    fn release(&mut self, until: u64) {
        if let Some(p) = self.held.take() {
            let duration = until.saturating_sub(self.end_time).clamp(1, u32::MAX as u64) as u32;
            let offset = (self.units(p.pts - self.start.unwrap_or(0)) as i64 - self.end_time as i64) as i32;
            self.end_time += duration as u64;
            self.ready.push(Sample { size: p.data.len() as u32, duration, offset, key: p.key });
            self.ready_data.extend_from_slice(&p.data);
        }
    }

    fn seconds_ready(&self) -> f64 {
        (self.end_time - self.ready_time) as f64 / self.scale as f64
    }
}

pub struct Mp4Writer<W: Write + Seek> {
    out: W,
    pos: u64,
    placeholder: u64,
    sequence: u32,
    video: VideoTrack,
    audio: Vec<AudioTrack>,
    /// Video first, then audio in order.
    tracks: Vec<Track>,
    /// Chapter starts in 100 ns units, with names.
    chapters: Vec<(i64, String)>,
}

impl<W: Write + Seek> Mp4Writer<W> {
    pub fn create(out: W, video: VideoTrack, audio: Vec<AudioTrack>) -> io::Result<Self> {
        // Whole-number rates get a finer clock so dropped frames still land on exact times.
        let mult = if video.fps.den == 1 { 1000 } else { 1 };
        let mut tracks = vec![Track::new(video.fps.num * mult, video.fps.den * mult)];
        tracks.extend(audio.iter().map(|a| Track::new(a.rate, 1024)));
        let mut w = Self { out, pos: 0, placeholder: 0, sequence: 0, video, audio, tracks, chapters: Vec::new() };

        let mut b = Boxes::default();
        b.boxed(b"ftyp", |b| {
            b.bytes(b"isom");
            b.u32(0x200);
            b.bytes(b"isomiso5iso6mp41");
        });
        w.placeholder = b.0.len() as u64;
        // Becomes the 16-byte header of the big `mdat` in `finalize`.
        b.boxed(b"free", |b| b.zeros(8));
        w.moov(&mut b, true);
        w.write(&b.0)?;
        Ok(w)
    }

    /// Bytes written so far.
    pub fn len(&self) -> u64 {
        self.pos
    }

    pub fn is_empty(&self) -> bool {
        self.tracks[0].start.is_none()
    }

    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.out.write_all(data)?;
        self.pos += data.len() as u64;
        Ok(())
    }

    /// Marks a spot players can jump to, on the same clock as the video.
    pub fn add_chapter(&mut self, at: i64, name: String) {
        self.chapters.push(((at - self.movie_start()).max(0), name));
    }

    /// Adds one Annex B access unit. `dts` must increase.
    pub fn write_video(&mut self, annex_b: &[u8], pts: i64, dts: i64, key: bool) -> io::Result<()> {
        let data = to_length_prefixed(self.video.codec, annex_b);
        self.tracks[0].push(Pending { data, pts, dts, key });
        if self.tracks[0].seconds_ready() * 1e7 >= FRAGMENT as f64 {
            self.flush_fragment()?;
        }
        Ok(())
    }

    /// Adds one raw AAC frame of 1024 samples to audio track `index`.
    pub fn write_audio(&mut self, index: usize, aac: &[u8], pts: i64) -> io::Result<()> {
        self.tracks[index + 1].push(Pending { data: aac.to_vec(), pts, dts: pts, key: true });
        Ok(())
    }

    fn movie_start(&self) -> i64 {
        self.tracks[0].start.unwrap_or(0)
    }

    fn flush_fragment(&mut self) -> io::Result<()> {
        if self.tracks.iter().all(|t| t.ready.is_empty()) {
            return Ok(());
        }
        self.sequence += 1;
        // Without an index there is no edit list either, so all tracks wait for the first picture.
        let movie_start = self.movie_start();
        let mut b = Boxes::default();
        let mut patches = Vec::new();
        b.boxed(b"moof", |b| {
            b.full(b"mfhd", 0, 0, |b| b.u32(self.sequence));
            for (i, t) in self.tracks.iter().enumerate().filter(|(_, t)| !t.ready.is_empty()) {
                let offset = t.units(t.start.unwrap_or(0) - movie_start);
                let reordered = t.lead > 0;
                b.boxed(b"traf", |b| {
                    // default-base-is-moof
                    b.full(b"tfhd", 0, 0x02_0000, |b| b.u32(i as u32 + 1));
                    b.full(b"tfdt", 1, 0, |b| b.u64(t.ready_time + offset));
                    // data offset, then per-sample duration, size, flags and maybe display offset
                    b.full(b"trun", 1, if reordered { 0xf01 } else { 0x701 }, |b| {
                        b.u32(t.ready.len() as u32);
                        patches.push(b.0.len());
                        b.u32(0);
                        for s in &t.ready {
                            b.u32(s.duration);
                            b.u32(s.size);
                            b.u32(if s.key { 0x0200_0000 } else { 0x0101_0000 });
                            if reordered {
                                b.u32(s.offset as u32);
                            }
                        }
                    });
                });
            }
        });
        let mut data_at = b.0.len() + 8;
        let mut patches = patches.into_iter();
        let base = self.pos;
        let mut total = 8usize;
        for t in self.tracks.iter_mut().filter(|t| !t.ready.is_empty()) {
            let at = patches.next().unwrap();
            b.0[at..at + 4].copy_from_slice(&(data_at as u32).to_be_bytes());
            t.chunks.push(Chunk { offset: base + data_at as u64, samples: t.ready.len() as u32 });
            data_at += t.ready_data.len();
            total += t.ready_data.len();
        }
        b.u32(total as u32);
        b.bytes(b"mdat");
        self.write(&b.0)?;
        for i in 0..self.tracks.len() {
            let data = std::mem::take(&mut self.tracks[i].ready_data);
            self.write(&data)?;
            let t = &mut self.tracks[i];
            // Hand the allocation back so steady-state recording does not reallocate.
            t.ready_data = data;
            t.ready_data.clear();
            t.samples.append(&mut t.ready);
            t.ready_time = t.end_time;
        }
        self.out.flush()
    }

    /// Writes remaining samples and the final index, and returns the underlying writer.
    pub fn finalize(mut self) -> io::Result<W> {
        for t in &mut self.tracks {
            let end = t.end_time + t.default_duration as u64;
            t.release(end);
        }
        self.flush_fragment()?;
        let end = self.pos;
        let mut b = Boxes::default();
        self.moov(&mut b, false);
        self.write(&b.0)?;
        self.out.flush()?;
        // Only now does the old header disappear, so a crash before this line loses nothing.
        let mut h = Boxes::default();
        h.u32(1);
        h.bytes(b"mdat");
        h.u64(end - self.placeholder);
        self.out.seek(SeekFrom::Start(self.placeholder))?;
        self.out.write_all(&h.0)?;
        self.out.flush()?;
        Ok(self.out)
    }

    /// The movie header. `init` writes the empty version used while fragments are appended.
    fn moov(&self, b: &mut Boxes, init: bool) {
        let movie_units = |t: &Track| (t.end_time as u128 * MOVIE_SCALE as u128 / t.scale as u128) as u64;
        let start = self.movie_start();
        let shift = |t: &Track| ((t.start.unwrap_or(start) - start) as i128 * MOVIE_SCALE as i128 / TICKS) as i64;
        let duration =
            self.tracks.iter().map(|t| (movie_units(t) as i64 + shift(t)).max(0) as u64).max().unwrap_or(0);

        b.boxed(b"moov", |b| {
            b.full(b"mvhd", 1, 0, |b| {
                b.zeros(16);
                b.u32(MOVIE_SCALE);
                b.u64(duration);
                b.u32(0x1_0000);
                b.u16(0x100);
                b.zeros(10);
                matrix(b);
                b.zeros(24);
                b.u32(self.tracks.len() as u32 + 1);
            });
            for (i, t) in self.tracks.iter().enumerate() {
                if !init && t.samples.is_empty() {
                    continue;
                }
                self.trak(b, i, movie_units(t), shift(t));
            }
            if !init && !self.chapters.is_empty() {
                b.boxed(b"udta", |b| {
                    b.full(b"chpl", 1, 0, |b| {
                        let list = &self.chapters[..self.chapters.len().min(255)];
                        b.u32(0);
                        b.u8(list.len() as u8);
                        for (at, name) in list {
                            b.u64(*at as u64);
                            b.u8(name.len().min(255) as u8);
                            b.bytes(&name.as_bytes()[..name.len().min(255)]);
                        }
                    });
                });
            }
            if init {
                b.boxed(b"mvex", |b| {
                    for i in 0..self.tracks.len() {
                        b.full(b"trex", 0, 0, |b| {
                            b.u32(i as u32 + 1);
                            b.u32(1);
                            b.zeros(12);
                        });
                    }
                });
            }
        });
    }

    fn trak(&self, b: &mut Boxes, index: usize, duration: u64, shift: i64) {
        let t = &self.tracks[index];
        let is_video = index == 0;
        b.boxed(b"trak", |b| {
            // Only the first audio track starts enabled, so players do not play all of them.
            let flags = if index <= 1 { 3 } else { 2 };
            b.full(b"tkhd", 1, flags, |b| {
                b.zeros(16);
                b.u32(index as u32 + 1);
                b.u32(0);
                b.u64((duration as i64 + shift).max(0) as u64);
                b.zeros(8);
                b.u16(0);
                b.u16(if is_video { 0 } else { 1 });
                b.u16(if is_video { 0 } else { 0x100 });
                b.u16(0);
                matrix(b);
                b.u32(if is_video { self.video.width << 16 } else { 0 });
                b.u32(if is_video { self.video.height << 16 } else { 0 });
            });
            if shift != 0 && !t.samples.is_empty() {
                b.boxed(b"edts", |b| {
                    b.full(b"elst", 1, 0, |b| {
                        b.u32(if shift > 0 { 2 } else { 1 });
                        if shift > 0 {
                            // An empty edit delays the track.
                            b.u64(shift as u64);
                            b.i64(-1);
                            b.u32(0x1_0000);
                        }
                        // A negative shift skips what was captured before the video began.
                        let skip = (-shift).max(0);
                        b.u64((duration as i64 - skip).max(0) as u64);
                        b.i64((skip as i128 * t.scale as i128 / MOVIE_SCALE as i128) as i64);
                        b.u32(0x1_0000);
                    });
                });
            }
            b.boxed(b"mdia", |b| {
                b.full(b"mdhd", 1, 0, |b| {
                    b.zeros(16);
                    b.u32(t.scale);
                    b.u64(t.end_time);
                    b.u16(0x55c4); // "und"
                    b.u16(0);
                });
                b.full(b"hdlr", 0, 0, |b| {
                    b.u32(0);
                    b.bytes(if is_video { b"vide" } else { b"soun" });
                    b.zeros(12);
                    b.bytes(if is_video { b"Video" } else { self.audio[index - 1].name.as_bytes() });
                    b.u8(0);
                });
                b.boxed(b"minf", |b| {
                    if is_video {
                        b.full(b"vmhd", 0, 1, |b| b.zeros(8));
                    } else {
                        b.full(b"smhd", 0, 0, |b| b.zeros(4));
                    }
                    b.boxed(b"dinf", |b| {
                        b.full(b"dref", 0, 0, |b| {
                            b.u32(1);
                            b.full(b"url ", 0, 1, |_| {});
                        });
                    });
                    b.boxed(b"stbl", |b| {
                        b.full(b"stsd", 0, 0, |b| {
                            b.u32(1);
                            if is_video { self.video_entry(b) } else { audio_entry(b, &self.audio[index - 1]) }
                        });
                        sample_tables(b, t, is_video);
                    });
                });
            });
        });
    }

    fn video_entry(&self, b: &mut Boxes) {
        let v = &self.video;
        let (entry, config) = match v.codec {
            Codec::H264 => (b"avc1", b"avcC"),
            Codec::Hevc => (b"hvc1", b"hvcC"),
        };
        b.boxed(entry, |b| {
            b.zeros(6);
            b.u16(1);
            b.zeros(16);
            b.u16(v.width as u16);
            b.u16(v.height as u16);
            b.u32(0x48_0000);
            b.u32(0x48_0000);
            b.u32(0);
            b.u16(1);
            b.zeros(32);
            b.u16(24);
            b.u16(0xffff);
            b.boxed(config, |b| b.bytes(&v.params.config_record(v.codec)));
            b.boxed(b"colr", |b| {
                b.bytes(b"nclx");
                // Primaries, transfer and matrix, then the range.
                let space = match v.color_space {
                    ColorSpace::Rec709 => [1, 1, 1],
                    ColorSpace::Rec601 => [6, 6, 6],
                    ColorSpace::Pq => [9, 16, 9],
                    ColorSpace::Hlg => [9, 18, 9],
                };
                space.into_iter().for_each(|v| b.u16(v));
                b.u8(if v.full_range { 0x80 } else { 0 });
            });
            if v.color_space == ColorSpace::Pq {
                // Tells screens what to expect: the colors in the order green, blue, red and white,
                // then the brightest and darkest light.
                b.boxed(b"mdcv", |b| {
                    [8500, 39850, 6550, 2300, 35400, 14600, 15635, 16450].into_iter().for_each(|n| b.u16(n));
                    b.u32(v.peak * 10_000);
                    b.u32(0);
                });
                b.boxed(b"clli", |b| (0..2).for_each(|_| b.u16(v.peak as u16)));
            }
        });
    }
}

fn matrix(b: &mut Boxes) {
    for v in [0x1_0000u32, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000] {
        b.u32(v);
    }
}

fn audio_entry(b: &mut Boxes, t: &AudioTrack) {
    b.boxed(b"mp4a", |b| {
        b.zeros(6);
        b.u16(1);
        b.zeros(8);
        b.u16(2);
        b.u16(16);
        b.u32(0);
        b.u32(t.rate << 16);
        b.full(b"esds", 0, 0, |b| {
            // ES descriptor > decoder config > AudioSpecificConfig
            b.bytes(&[3, 25, 0, 0, 0]);
            b.bytes(&[4, 17, 0x40, 0x15, 0, 0, 0]);
            b.u32(t.bitrate);
            b.u32(t.bitrate);
            b.bytes(&[5, 2]);
            b.bytes(&t.config());
            b.bytes(&[6, 1, 2]);
        });
    });
}

fn sample_tables(b: &mut Boxes, t: &Track, is_video: bool) {
    // Runs of equal values, as `stts` and `stsc` want them.
    let mut times: Vec<(u32, u32)> = Vec::new();
    for s in &t.samples {
        match times.last_mut() {
            Some((n, d)) if *d == s.duration => *n += 1,
            _ => times.push((1, s.duration)),
        }
    }
    b.full(b"stts", 0, 0, |b| {
        b.u32(times.len() as u32);
        for (n, d) in times {
            b.u32(n);
            b.u32(d);
        }
    });
    if t.samples.iter().any(|s| s.offset != 0) {
        let mut offsets: Vec<(u32, i32)> = Vec::new();
        for s in &t.samples {
            match offsets.last_mut() {
                Some((n, o)) if *o == s.offset => *n += 1,
                _ => offsets.push((1, s.offset)),
            }
        }
        b.full(b"ctts", 1, 0, |b| {
            b.u32(offsets.len() as u32);
            for (n, o) in offsets {
                b.u32(n);
                b.u32(o as u32);
            }
        });
    }
    if is_video && !t.samples.is_empty() {
        let keys: Vec<u32> = t.samples.iter().enumerate().filter(|(_, s)| s.key).map(|(i, _)| i as u32 + 1).collect();
        b.full(b"stss", 0, 0, |b| {
            b.u32(keys.len() as u32);
            keys.iter().for_each(|k| b.u32(*k));
        });
    }
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for (i, c) in t.chunks.iter().enumerate() {
        if runs.last().is_none_or(|r| r.1 != c.samples) {
            runs.push((i as u32 + 1, c.samples));
        }
    }
    b.full(b"stsc", 0, 0, |b| {
        b.u32(runs.len() as u32);
        for (first, n) in runs {
            b.u32(first);
            b.u32(n);
            b.u32(1);
        }
    });
    b.full(b"stsz", 0, 0, |b| {
        b.u32(0);
        b.u32(t.samples.len() as u32);
        t.samples.iter().for_each(|s| b.u32(s.size));
    });
    b.full(b"co64", 0, 0, |b| {
        b.u32(t.chunks.len() as u32);
        t.chunks.iter().for_each(|c| b.u64(c.offset));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn be32(d: &[u8], at: usize) -> usize {
        u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) as usize
    }

    /// Lists `(kind, body range)` for the boxes in a range, checking that sizes add up exactly.
    fn list(d: &[u8], mut at: usize, end: usize) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        while at < end {
            let (mut size, mut head) = (be32(d, at), 8);
            if size == 1 {
                size = u64::from_be_bytes(d[at + 8..at + 16].try_into().unwrap()) as usize;
                head = 16;
            }
            assert!(size >= head && at + size <= end, "bad box size at {at}");
            out.push((String::from_utf8_lossy(&d[at + 4..at + 8]).into(), at + head, at + size));
            at += size;
        }
        out
    }

    fn find(d: &[u8], range: (usize, usize), path: &[&str]) -> (usize, usize) {
        let mut r = range;
        for p in path {
            let (_, a, b) = list(d, r.0, r.1).into_iter().find(|x| x.0 == *p).unwrap_or_else(|| panic!("no {p}"));
            r = (a, b);
        }
        r
    }

    fn track() -> VideoTrack {
        let params = ParameterSets { vps: vec![], sps: vec![0x67, 100, 0, 51, 1], pps: vec![0x68, 1] };
        let (color_space, full_range) = (ColorSpace::Rec709, false);
        VideoTrack { codec: Codec::H264, width: 1920, height: 1080, fps: Fps::new(60, 1), color_space, full_range, peak: 1000, params }
    }

    /// Writes `n` frames whose payload encodes the frame number.
    fn fill(w: &mut Mp4Writer<Cursor<Vec<u8>>>, n: u32) {
        for i in 0..n {
            let mut nal = vec![0, 0, 0, 1, 0x65, 0xab];
            nal.extend(i.to_be_bytes().map(|b| b | 0x80));
            let at = Fps::new(60, 1).frame_time(i as u64) + 5_000_000;
            w.write_video(&nal, at, at, i % 120 == 0).unwrap();
        }
        for i in 0..n as i64 * 800 / 1024 {
            w.write_audio(0, &[i as u8 | 0x80; 7], 5_000_000 + 100_000 + i * 10_240_000 / 48).unwrap();
        }
    }

    #[test]
    fn fragmented_file_is_valid_before_finalize() {
        let audio = vec![AudioTrack { name: "Mix".into(), bitrate: 192_000, rate: 48_000 }];
        let mut w = Mp4Writer::create(Cursor::new(Vec::new()), track(), audio).unwrap();
        fill(&mut w, 200);
        let d = w.out.get_ref().clone();
        let kinds: Vec<_> = list(&d, 0, d.len()).into_iter().map(|x| x.0).collect();
        assert_eq!(kinds[..5], ["ftyp", "free", "moov", "moof", "mdat"]);
        find(&d, (0, d.len()), &["moov", "mvex", "trex"]);
    }

    #[test]
    fn finalized_index_points_at_the_right_bytes() {
        let audio = vec![AudioTrack { name: "Mix".into(), bitrate: 192_000, rate: 48_000 }];
        let mut w = Mp4Writer::create(Cursor::new(Vec::new()), track(), audio).unwrap();
        fill(&mut w, 200);
        let d = w.finalize().unwrap().into_inner();
        let top = list(&d, 0, d.len());
        assert_eq!(top.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["ftyp", "mdat", "moov"]);

        let moov = (top[2].1, top[2].2);
        let stbl = find(&d, moov, &["trak", "mdia", "minf", "stbl"]);
        let at = |k: &str| find(&d, stbl, &[k]).0 + 4;
        // One run: 200 frames of 1000/60000 s.
        assert_eq!((be32(&d, at("stts")), be32(&d, at("stts") + 4), be32(&d, at("stts") + 8)), (1, 200, 1000));
        assert_eq!((be32(&d, at("stss")), be32(&d, at("stss") + 8)), (2, 121));
        assert_eq!(be32(&d, at("stsz") + 4), 200);

        // Walk chunks and compare every sample with what was written.
        let (co, sc) = (at("co64"), at("stsc"));
        let runs: Vec<_> = (0..be32(&d, sc)).map(|i| (be32(&d, sc + 4 + i * 12), be32(&d, sc + 8 + i * 12))).collect();
        let mut n = 0u32;
        for c in 0..be32(&d, co) {
            let mut off = u64::from_be_bytes(d[co + 4 + c * 8..co + 12 + c * 8].try_into().unwrap()) as usize;
            for _ in 0..runs.iter().rev().find(|r| r.0 <= c + 1).unwrap().1 {
                let mut want = vec![0, 0, 0, 6, 0x65, 0xab];
                want.extend(n.to_be_bytes().map(|b| b | 0x80));
                assert_eq!(&d[off..off + 10], &want[..]);
                off += 10;
                n += 1;
            }
        }
        assert_eq!(n, 200);

        // Audio began 10 ms after the video, so its track opens with an empty edit.
        let audio = list(&d, moov.0, moov.1).into_iter().filter(|x| x.0 == "trak").nth(1).unwrap();
        let elst = find(&d, (audio.1, audio.2), &["edts", "elst"]).0;
        assert_eq!(be32(&d, elst + 4), 2);
        assert_eq!(be32(&d, elst + 12), 100);
    }

    /// I0 P3 B1 B2 P6 B4 B5 ..., decoded two frames ahead of time.
    #[test]
    fn b_frames_keep_their_display_order() {
        let mut w = Mp4Writer::create(Cursor::new(Vec::new()), track(), vec![]).unwrap();
        let t = |i: i64| 5_000_000 + if i < 0 { -Fps::new(60, 1).frame_time(-i as u64) } else { Fps::new(60, 1).frame_time(i as u64) };
        let shown: Vec<i64> = std::iter::once(0).chain((0..40).flat_map(|g| [g * 3 + 3, g * 3 + 1, g * 3 + 2])).collect();
        for (i, s) in shown.iter().enumerate() {
            w.write_video(&[0, 0, 1, 0x65, 1], t(*s), t(i as i64 - 2), i == 0).unwrap();
        }
        w.add_chapter(t(60), "Half".into());
        let d = w.finalize().unwrap().into_inner();
        let moov = find(&d, (0, d.len()), &["moov"]);
        let stbl = find(&d, moov, &["trak", "mdia", "minf", "stbl"]);
        let at = find(&d, stbl, &["ctts"]).0 + 4;
        let (mut shows, mut n) = (Vec::new(), 0);
        for r in 0..be32(&d, at) {
            for _ in 0..be32(&d, at + 4 + r * 8) {
                shows.push(n * 1000 + be32(&d, at + 8 + r * 8) as i32 as i64);
                n += 1;
            }
        }
        assert_eq!(shows, shown.iter().map(|s| s * 1000).collect::<Vec<_>>());
        let chapters = find(&d, moov, &["udta", "chpl"]).0;
        assert_eq!(d[chapters + 8], 1);
        assert_eq!(be32(&d, chapters + 13), 10_000_000);
        assert_eq!(&d[chapters + 18..chapters + 22], b"Half");
    }

    #[test]
    fn dropped_frames_lengthen_the_previous_sample() {
        let mut w = Mp4Writer::create(Cursor::new(Vec::new()), track(), vec![]).unwrap();
        for i in [0u64, 1, 4, 5] {
            let at = Fps::new(60, 1).frame_time(i);
            w.write_video(&[0, 0, 1, 0x65, 1], at, at, i == 0).unwrap();
        }
        w.tracks[0].release(6000);
        let d: Vec<_> = w.tracks[0].ready.iter().map(|s| s.duration).collect();
        assert_eq!(d, [1000, 3000, 1000, 1000]);
    }
}
