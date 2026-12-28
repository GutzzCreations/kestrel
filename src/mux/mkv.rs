//! Turns MKV recordings, such as those OBS makes, into MP4 without touching picture or sound.

use super::mp4::{AudioTrack, Mp4Writer, VideoTrack};
use crate::{
    encode::bitstream::ParameterSets,
    model::{Codec, ColorSpace, Fps},
};
use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read},
    path::{Path, PathBuf},
};

type Outcome<T> = Result<T, String>;

const UNKNOWN: u64 = u64::MAX;

struct Input {
    file: BufReader<File>,
    pos: u64,
    len: u64,
}

impl Input {
    fn bytes(&mut self, n: u64) -> io::Result<Vec<u8>> {
        // A damaged length must not ask for all the memory there is.
        if n > self.len - self.pos.min(self.len) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut b = vec![0; n as usize];
        self.file.read_exact(&mut b)?;
        self.pos += n;
        Ok(b)
    }

    fn go(&mut self, to: u64) -> io::Result<()> {
        self.file.seek_relative(to as i64 - self.pos as i64)?;
        self.pos = to;
        Ok(())
    }

    /// A number whose length is in its first byte. `keep` leaves the length mark in, as ids have it.
    fn number(&mut self, keep: bool) -> io::Result<(u64, u32)> {
        let first = self.bytes(1)?[0];
        let n = first.leading_zeros() + 1;
        if n > 8 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut v = if keep { first as u64 } else { first as u64 & ((1u64 << (8 - n)) - 1) };
        for b in self.bytes(n as u64 - 1)? {
            v = v << 8 | b as u64;
        }
        let unknown = !keep && v == (1u64 << (7 * n)) - 1;
        Ok((if unknown { UNKNOWN } else { v }, n))
    }
}

#[derive(Default)]
struct Track {
    number: u64,
    kind: u64,
    codec: String,
    private: Vec<u8>,
    size: (u32, u32),
    /// Nanoseconds per frame, if the file says so.
    frame: u64,
    rate: f64,
    name: String,
    encoded: bool,
    /// Range, transfer and matrix, primaries, and the peak in nits.
    range: u64,
    transfer: u64,
    matrix: u64,
    peak: u32,
    parts: Vec<Part>,
}

/// One frame in the file.
struct Part {
    at: u64,
    size: u32,
    key: bool,
    /// 100 ns units.
    time: i64,
}

fn uint(b: &[u8]) -> u64 {
    b.iter().fold(0, |v, b| v << 8 | *b as u64)
}

fn float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f32::from_be_bytes(b.try_into().unwrap()) as f64,
        8 => f64::from_be_bytes(b.try_into().unwrap()),
        _ => 0.0,
    }
}

/// Reads the structure of the whole file. One that was cut off gives what is there.
fn scan(f: &mut Input) -> Outcome<Vec<Track>> {
    let (mut tracks, mut scale, mut cluster) = (Vec::<Track>::new(), 1_000_000u64, 0u64);
    let head = f.number(true).map(|h| h.0);
    if head.ok() != Some(0x1A45_DFA3) {
        return Err("This is not an MKV file".into());
    }
    let skip = f.number(false).map_err(|e| e.to_string())?.0;
    f.go(f.pos.saturating_add(skip)).map_err(|e| e.to_string())?;
    while f.pos < f.len {
        let (Ok((id, _)), Ok((size, _))) = (f.number(true), f.number(false)) else { break };
        match id {
            // Everything that only holds other things: segment, info, tracks, cluster and so on.
            0x1853_8067 | 0x1549_A966 | 0x1654_AE6B | 0x1F43_B675 | 0xE0 | 0xE1 | 0x55B0 | 0x55D0 | 0xA0 => continue,
            0xAE => {
                tracks.push(Track::default());
                continue;
            }
            _ if size == UNKNOWN => break,
            0xA3 | 0xA1 => {
                let end = f.pos + size;
                if end > f.len || block(f, &mut tracks, cluster, scale, end, id == 0xA3).is_err() || f.go(end).is_err() {
                    break;
                }
                continue;
            }
            // Says that a block depends on another one, and comes after it.
            0xFB => {
                if let Some(p) = tracks.iter_mut().filter_map(|t| t.parts.last_mut()).max_by_key(|p| p.at) {
                    p.key = false;
                }
            }
            _ => {}
        }
        if size > 1 << 20 || !matches!(id, 0x2AD7B1 | 0xE7 | 0xD7 | 0x83 | 0x86 | 0x63A2 | 0xB0 | 0xBA | 0x23E383 | 0xB5 | 0x536E | 0x6D80 | 0x55B1 | 0x55B9 | 0x55BA | 0x55D9) {
            if f.go(f.pos.saturating_add(size)).is_err() {
                break;
            }
            continue;
        }
        let Ok(b) = f.bytes(size) else { break };
        let text = || String::from_utf8_lossy(&b).trim_end_matches('\0').to_string();
        match id {
            0x2AD7B1 => scale = uint(&b).max(1),
            0xE7 => cluster = uint(&b),
            _ => {
                let Some(t) = tracks.last_mut() else { continue };
                match id {
                    0xD7 => t.number = uint(&b),
                    0x83 => t.kind = uint(&b),
                    0x86 => t.codec = text(),
                    0x63A2 => t.private = b,
                    0xB0 => t.size.0 = uint(&b) as u32,
                    0xBA => t.size.1 = uint(&b) as u32,
                    0x23E383 => t.frame = uint(&b),
                    0xB5 => t.rate = float(&b),
                    0x536E => t.name = text(),
                    0x6D80 => t.encoded = true,
                    0x55B1 => t.matrix = uint(&b),
                    0x55B9 => t.range = uint(&b),
                    0x55BA => t.transfer = uint(&b),
                    _ => t.peak = float(&b) as u32,
                }
            }
        }
    }
    Ok(tracks)
}

fn block(f: &mut Input, tracks: &mut [Track], cluster: u64, scale: u64, end: u64, simple: bool) -> io::Result<()> {
    let number = f.number(false)?.0;
    let head = f.bytes(3)?;
    let time = cluster as i64 + i16::from_be_bytes([head[0], head[1]]) as i64;
    let Some(t) = tracks.iter_mut().find(|t| t.number == number) else { return Ok(()) };
    let time = (time as i128 * scale as i128 / 100) as i64;
    let key = !simple || head[2] & 0x80 != 0;
    // Several small frames can share one block.
    let mut sizes = Vec::new();
    let lacing = head[2] >> 1 & 3;
    if lacing != 0 {
        let more = f.bytes(1)?[0] as usize;
        match lacing {
            1 => {
                for _ in 0..more {
                    let mut n = 0;
                    loop {
                        let b = f.bytes(1)?[0];
                        n += b as u64;
                        if b < 255 {
                            break;
                        }
                    }
                    sizes.push(n);
                }
            }
            2 => sizes = vec![(end - f.pos) / (more as u64 + 1); more],
            _ => {
                for i in 0..more {
                    let (v, n) = f.number(false)?;
                    let last = sizes.last().copied().unwrap_or(0) as i64;
                    sizes.push(if i == 0 { v } else { (last + v as i64 - ((1i64 << (7 * n - 1)) - 1)).max(0) as u64 });
                }
            }
        }
    }
    let used: u64 = sizes.iter().sum();
    sizes.push((end - f.pos).checked_sub(used).ok_or(io::ErrorKind::InvalidData)?);
    let mut at = f.pos;
    for (i, size) in sizes.into_iter().enumerate() {
        let step = if t.frame > 0 { t.frame as i64 / 100 } else { (1024e7 / t.rate.max(1.0)) as i64 };
        t.parts.push(Part { at, size: size as u32, key, time: time + i as i64 * step });
        at += size;
    }
    Ok(())
}

/// The parameter sets inside an `avcC` or `hvcC` record, and how long its frames' lengths are.
fn parameters(codec: Codec, b: &[u8]) -> Option<(ParameterSets, usize)> {
    let mut p = ParameterSets::default();
    let set = |at: usize| -> Option<(Vec<u8>, usize)> {
        let n = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
        Some((b.get(at + 2..at + 2 + n)?.to_vec(), at + 2 + n))
    };
    if codec == Codec::H264 {
        let (sps, at) = set(6)?;
        (p.sps, p.pps) = (sps, set(at + 1)?.0);
        return (p.sps.len() >= 4).then_some((p, (b[4] & 3) as usize + 1));
    }
    let mut at = 23;
    for _ in 0..*b.get(22)? {
        let kind = b.get(at)? & 0x3f;
        let count = u16::from_be_bytes(b.get(at + 1..at + 3)?.try_into().ok()?);
        at += 3;
        for _ in 0..count {
            let (nal, next) = set(at)?;
            at = next;
            match kind {
                32 => p.vps = nal,
                33 => p.sps = nal,
                34 => p.pps = nal,
                _ => {}
            }
        }
    }
    (!p.vps.is_empty() && !p.sps.is_empty() && !p.pps.is_empty()).then_some((p, (b[21] & 3) as usize + 1))
}

/// Writes an MP4 next to an MKV file and returns where. The original stays.
pub fn convert(path: &Path) -> Outcome<PathBuf> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    let mut f = Input { file: BufReader::with_capacity(1 << 18, file), pos: 0, len };
    let tracks = scan(&mut f)?;
    let mut video = None;
    let mut sound = Vec::new();
    for t in tracks {
        if t.parts.is_empty() || !matches!(t.kind, 1 | 2) {
            continue;
        }
        if t.encoded {
            return Err("This file is compressed in a way MP4 does not know".into());
        }
        match (t.kind, t.codec.as_str()) {
            (1, "V_MPEG4/ISO/AVC") if video.is_none() => video = Some((Codec::H264, t)),
            (1, "V_MPEGH/ISO/HEVC") if video.is_none() => video = Some((Codec::Hevc, t)),
            (1, _) if video.is_some() => {}
            (2, "A_AAC") if t.private.starts_with(&[0x12, 0x10]) || t.private.starts_with(&[0x11, 0x90]) => sound.push(t),
            (_, other) => {
                let name = other.trim_start_matches(['V', 'A']).trim_start_matches('_');
                let what = if t.kind == 1 { "H.264 and HEVC video" } else { "stereo AAC sound" };
                return Err(format!("This file has {name}, and only {what} can be converted"));
            }
        }
    }
    let (codec, mut v) = video.ok_or("There is no video in this file")?;
    let (params, prefix) = parameters(codec, &v.private).ok_or("The video in this file has no header")?;

    // Times are rounded to a millisecond in most files. The frame rate tells what they were.
    let mut shown: Vec<i64> = v.parts.iter().map(|p| p.time).collect();
    shown.sort_unstable();
    let (first, last) = (shown[0], shown[shown.len() - 1]);
    let step = if v.frame > 0 {
        v.frame as f64 / 100.0
    } else {
        ((last - first) as f64 / (shown.len() - 1).max(1) as f64).max(1.0)
    };
    let fps = [24.0, 25.0, 30.0, 48.0, 50.0, 60.0, 72.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 240.0]
        .iter()
        .flat_map(|n| [Fps::new(*n as u32, 1), Fps::new(*n as u32 * 1000, 1001)])
        .min_by(|a, b| (1e7 / a.as_f64() - step).abs().total_cmp(&(1e7 / b.as_f64() - step).abs()))
        .unwrap();
    let step = if v.frame > 0 && (1e7 / fps.as_f64() - step).abs() < 5.0 { 1e7 / fps.as_f64() } else { step };
    let exact = |t: i64| {
        let grid = first + (((t - first) as f64 / step).round() * step).round() as i64;
        if (grid - t).abs() <= 11_000 { grid } else { t }
    };
    v.parts.iter_mut().for_each(|p| p.time = exact(p.time));
    shown.iter_mut().for_each(|t| *t = exact(*t));
    // Frames are stored in decoding order. They have to be decoded early enough for all of them.
    let delay = shown.iter().zip(&v.parts).map(|(d, p)| d - p.time).max().unwrap_or(0).max(0);

    let color_space = match (v.transfer, v.matrix) {
        (16, _) => ColorSpace::Pq,
        (18, _) => ColorSpace::Hlg,
        (_, 5 | 6) => ColorSpace::Rec601,
        _ => ColorSpace::Rec709,
    };
    let track = VideoTrack {
        codec,
        width: v.size.0,
        height: v.size.1,
        fps,
        color_space,
        full_range: v.range == 2,
        peak: if v.peak == 0 { 1000 } else { v.peak },
        params,
    };
    let name = |i: usize, t: &Track| if t.name.is_empty() { format!("Track {}", i + 1) } else { t.name.clone() };
    let rate = |t: &Track| if t.private[0] == 0x12 { 44_100 } else { 48_000 };
    let bytes = |t: &Track| t.parts.iter().map(|p| p.size as u64).sum::<u64>();
    let audio = sound.iter().enumerate().map(|(i, t)| {
        let seconds = t.parts.len() as f64 * 1024.0 / rate(t) as f64;
        AudioTrack { name: name(i, t), bitrate: (bytes(t) as f64 * 8.0 / seconds) as u32, rate: rate(t) }
    });
    let audio: Vec<_> = audio.collect();

    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (mut to, mut n) = (path.with_extension("mp4"), 2);
    while to.exists() {
        to = path.with_file_name(format!("{stem} ({n}).mp4"));
        n += 1;
    }
    let write = || -> io::Result<()> {
        let out = BufWriter::with_capacity(1 << 18, File::create_new(&to)?);
        let mut w = Mp4Writer::create(out, track, audio)?;
        let (mut at, mut heard) = (vec![0; sound.len()], vec![0i64; sound.len()]);
        for (i, p) in v.parts.iter().enumerate() {
            f.go(p.at)?;
            let data = f.bytes(p.size as u64)?;
            let (mut nals, mut rest) = (Vec::with_capacity(data.len() + 16), &data[..]);
            while rest.len() > prefix {
                let n = (uint(&rest[..prefix]) as usize).min(rest.len() - prefix);
                nals.extend([0, 0, 0, 1]);
                nals.extend_from_slice(&rest[prefix..prefix + n]);
                rest = &rest[prefix + n..];
            }
            w.write_video(&nals, p.time, shown[i] - delay, p.key)?;
            for (j, t) in sound.iter().enumerate() {
                while let Some(a) = t.parts.get(at[j]).filter(|a| a.time <= p.time || i + 1 == v.parts.len()) {
                    // Steps are exact unless there is a real gap.
                    let next = heard[j] + 1024 * 10_000_000 / rate(t) as i64;
                    let time = if at[j] > 0 && (a.time - next).abs() < 100_000 { next } else { a.time };
                    f.go(a.at)?;
                    w.write_audio(j, &f.bytes(a.size as u64)?, time)?;
                    (heard[j], at[j]) = (time, at[j] + 1);
                }
            }
        }
        w.finalize()?.into_inner().map_err(|e| e.into_error())?.sync_all()
    };
    match write() {
        Ok(()) => Ok(to),
        Err(e) => {
            // Ours, and incomplete. A file someone else made in the meantime stays.
            if e.kind() != io::ErrorKind::AlreadyExists {
                let _ = std::fs::remove_file(&to);
            }
            Err(format!("The converted file could not be written: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &[u8], data: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend((data.len() as u64 | 1 << 56).to_be_bytes());
        v.extend(data);
        v
    }

    /// A short file as OBS writes them: B-frames, rounded times, and no known length.
    fn sample() -> Vec<u8> {
        let avcc = [&[1u8, 100, 0, 51, 0xff, 0xe1, 0, 5, 0x67, 100, 0, 51, 1, 1, 0, 2, 0x68, 1][..]].concat();
        let video = [
            el(&[0xD7], &[1]),
            el(&[0x83], &[1]),
            el(&[0x86], b"V_MPEG4/ISO/AVC"),
            el(&[0x63, 0xA2], &avcc),
            el(&[0x23, 0xE3, 0x83], &16_666_667u32.to_be_bytes()),
            el(&[0xE0], &[el(&[0xB0], &[7, 128]), el(&[0xBA], &[4, 56])].concat()),
        ];
        let audio = [
            el(&[0xD7], &[2]),
            el(&[0x83], &[2]),
            el(&[0x86], b"A_AAC"),
            el(&[0x63, 0xA2], &[0x11, 0x90]),
            el(&[0xE1], &el(&[0xB5], &48000f32.to_be_bytes())),
        ];
        let mut blocks = el(&[0xE7], &[0]);
        for (i, order) in [0, 2, 1, 4, 3, 6, 5].into_iter().enumerate() {
            let ms = (order as f64 * 16.6667).round() as i16;
            let mut b = vec![0x81];
            b.extend(ms.to_be_bytes());
            b.extend([if i == 0 { 0x80 } else { 0 }, 0, 0, 0, 3, 0x41, 7, order + 1]);
            blocks.extend(el(&[0xA3], &b));
            // Two sound frames in one block, sizes 2 and 3.
            let ms = (i as f64 * 2.0 * 21.3333).round() as i16;
            let mut b = vec![0x82];
            b.extend(ms.to_be_bytes());
            b.extend([0x86, 1, 0x82, 1, 2, 3, 4, 5]);
            blocks.extend(el(&[0xA3], &b));
        }
        let tracks = el(&[0x16, 0x54, 0xAE, 0x6B], &[el(&[0xAE], &video.concat()), el(&[0xAE], &audio.concat())].concat());
        let open = |id: &[u8]| [id, &[0x01, 255, 255, 255, 255, 255, 255, 255]].concat();
        [el(&[0x1A, 0x45, 0xDF, 0xA3], &[]), open(&[0x18, 0x53, 0x80, 0x67]), tracks, open(&[0x1F, 0x43, 0xB6, 0x75]), blocks].concat()
    }

    #[test]
    fn an_mkv_becomes_an_mp4_even_when_cut_off() {
        let dir = std::env::temp_dir().join(format!("kestrel-mkv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("clip.mkv");
        for cut in [0, 5] {
            let all = sample();
            std::fs::write(&from, &all[..all.len() - cut]).unwrap();
            let mut f = Input { file: BufReader::new(File::open(&from).unwrap()), pos: 0, len: (all.len() - cut) as u64 };
            let t = scan(&mut f).unwrap();
            assert_eq!((t[0].parts.len(), t[1].parts.len(), t[0].size), (7, if cut == 0 { 14 } else { 12 }, (1920, 1080)));
            assert_eq!((t[1].parts[0].size, t[1].parts[1].size), (2, 3));
            let to = convert(&from).unwrap();
            assert_eq!(to, if cut == 0 { dir.join("clip.mp4") } else { dir.join("clip (2).mp4") });
            let d = std::fs::read(&to).unwrap();
            // The last index is the complete one. Offsets put the frames in order: 0, 2, 1, 4, 3...
            let at = d.windows(4).rposition(|w| w == b"ctts").unwrap();
            let n = |i: usize| i32::from_be_bytes(d[at + 8 + i * 4..][..4].try_into().unwrap());
            let offsets: Vec<i32> = (0..n(0) as usize).flat_map(|i| vec![n(2 + 2 * i); n(1 + 2 * i) as usize]).collect();
            let shown: Vec<i32> = offsets.iter().enumerate().map(|(i, o)| i as i32 * 1000 + o).collect();
            assert_eq!(shown, [0, 2000, 1000, 4000, 3000, 6000, 5000]);
        }
        std::fs::write(&from, b"nothing of the kind").unwrap();
        assert!(convert(&from).unwrap_err().contains("not an MKV"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
