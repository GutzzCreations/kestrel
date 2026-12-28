//! Records without the UI and checks the result by decoding it with Media Foundation.
//!
//! `record <width> <height> <fps> <seconds> <h264|hevc> <out folder> [replay] [screen] [name=value ...]`
//! Names: rate, kbps, level, preset, tuning, multipass, bframes, lookahead, canvas, split, tracks, full.
//! `record check <file>`

use kestrel::{
    engine::{Command, Engine, Event},
    gpu::Gpu,
    model::*,
};
use std::{path::Path, time::Duration, time::Instant};
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::{StructuredStorage::PROPVARIANT, *}},
    core::HSTRING,
};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "convert" {
        let to = kestrel::mux::mkv::convert(Path::new(&a[1])).unwrap();
        println!("{}", to.display());
        return check(&to);
    }
    if a[0] == "check" {
        return check(Path::new(&a[1]));
    }
    let n = |i: usize| a[i].parse::<u32>().unwrap();
    let has = |s: &str| a.iter().any(|x| x == s);
    let mut settings = Settings::default();
    settings.video = VideoSettings {
        width: n(0),
        height: n(1),
        fps: Fps::new(n(2), 1),
        codec: if a[4] == "hevc" { Codec::Hevc } else { Codec::H264 },
        ..Default::default()
    };
    let v = &mut settings.video;
    for (name, value) in a.iter().filter_map(|x| x.split_once('=')) {
        let number = || value.parse::<u32>().unwrap();
        match name {
            "rate" => {
                v.quality = Quality::Custom;
                v.rate = match value {
                    "cbr" => Rate::Constant,
                    "vbr" => Rate::Variable,
                    "cqp" => Rate::Fixed,
                    "cq" => Rate::Target,
                    "lossless" => Rate::Lossless,
                    _ => panic!("{value}"),
                };
            }
            "kbps" => v.custom_kbps = number(),
            "level" => v.level = number(),
            "preset" => v.preset = number() as u8,
            "tuning" => v.tuning = [Tuning::Quality, Tuning::LowLatency, Tuning::UltraLowLatency][number() as usize],
            "multipass" => v.multipass = [Multipass::Off, Multipass::Quarter, Multipass::Full][number() as usize],
            "bframes" => v.b_frames = number(),
            "lookahead" => v.look_ahead = number() == 1,
            "full" => v.full_range = number() == 1,
            "canvas" => {
                let (w, h) = value.split_once('x').unwrap();
                v.canvas = (w.parse().unwrap(), h.parse().unwrap());
            }
            "extra" => v.extra = value.replace('+', "="),
            "hdr" => v.color_space = if value == "hlg" { ColorSpace::Hlg } else { ColorSpace::Pq },
            "split" => {
                settings.output.split = Split::Size;
                settings.output.split_mb = number();
            }
            "minutes" => (settings.output.split, settings.output.split_minutes) = (Split::Time, number()),
            "audio" => settings.audio.bitrate_kbps = number(),
            "khz44" => settings.audio.sample_rate = 44_100,
            "tracks" => settings.audio.layout = if number() > 1 { TrackLayout::Separate } else { TrackLayout::Mixed },
            _ => panic!("{name}"),
        }
    }
    let canvas = settings.video.canvas_size();
    // Never records the microphone of whoever runs this.
    settings.audio.channels[1].enabled = false;
    settings.output.folder = Some(a[5].clone().into());
    settings.output.overwrite = has("replace");
    settings.output.pattern = if has("replace") { "same" } else { "{date} {time}" }.into();
    settings.replay.enabled = has("replay");

    // Lots of motion, so every frame has to be composited, converted and encoded.
    let mut p = Project { canvas, ..Default::default() };
    p.scene_mut().items.retain(|_| has("screen"));
    let (w, h) = (canvas.0 as f32, canvas.1 as f32);
    for i in 0..12u8 {
        let id = p.add_item("box", SourceKind::Color { color: [i * 20, 255 - i * 20, 128, 200] });
        let item = p.item_mut(id).unwrap();
        item.layout = Layout::Free;
        (item.transform.w, item.transform.h) = (w / 6.0, h / 6.0);
    }
    let animate = |p: &mut Project, t: f32| {
        for (i, item) in p.scene_mut().items.iter_mut().filter(|i| i.name == "box").enumerate() {
            let a = t * (1.0 + i as f32 * 0.2) + i as f32;
            item.transform.x = w * (0.42 + 0.4 * a.cos());
            item.transform.y = h * (0.42 + 0.4 * (a * 1.3).sin());
        }
        p.scene().clone()
    };

    settings.sanitize();
    let gpu = Gpu::new().unwrap();
    let scene = animate(&mut p, 0.0);
    let engine = Engine::start(&gpu, settings, scene, || {});
    let start = Instant::now();
    let seconds = n(3) as f32;
    let lead = if has("replay") { 0.7 } else { 0.0 };
    let mut started = false;
    // Pauses for a second in the middle.
    let mut toggles = if has("pause") { vec![seconds * 0.6 + 1.0, seconds * 0.6] } else { vec![] };
    let (mut stopped, mut last_stats, mut saved) = (false, Default::default(), Vec::new());
    loop {
        let t = start.elapsed().as_secs_f32();
        engine.send(Command::Scene(animate(&mut p, t)));
        std::thread::sleep(Duration::from_millis(4));
        if !started && t >= lead {
            started = true;
            engine.send(Command::StartRecording);
        }
        if toggles.last().is_some_and(|at| t >= *at) {
            toggles.pop();
            engine.send(Command::TogglePause);
        }
        if t < seconds + lead {
            last_stats = engine.shared.stats.lock().clone();
        } else if !stopped {
            stopped = true;
            if has("replay") {
                engine.send(Command::SaveReplay);
            }
            engine.send(Command::StopRecording);
        }
        let mut done = t > seconds + 10.0;
        for e in engine.shared.events.lock().drain(..) {
            println!("{e:?}");
            if let Event::RecordingSaved { path, .. } | Event::ReplaySaved(path) | Event::PartSaved(path) = &e {
                // Checked at the end: decoding takes a while and would delay the stop.
                saved.push(path.clone());
            }
            done |= matches!(e, Event::RecordingSaved { .. } | Event::Error(_));
        }
        if done {
            break;
        }
    }
    saved.iter().for_each(|p| check(p));
    println!("engine: {} frames, {} dropped, {} late", last_stats.frames, last_stats.dropped, last_stats.late);
}

/// Decodes the whole file and reports what a player would see.
fn check(path: &Path) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let mut a = None;
        MFCreateAttributes(&mut a, 1).unwrap();
        let a = a.unwrap();
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).unwrap();
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &a).unwrap();
        for stream in 0..4u32 {
            let Ok(native) = reader.GetNativeMediaType(stream, 0) else { break };
            let video = native.GetGUID(&MF_MT_MAJOR_TYPE).unwrap() == MFMediaType_Video;
            let want = MFCreateMediaType().unwrap();
            want.SetGUID(&MF_MT_MAJOR_TYPE, if video { &MFMediaType_Video } else { &MFMediaType_Audio }).unwrap();
            want.SetGUID(&MF_MT_SUBTYPE, if video { &MFVideoFormat_NV12 } else { &MFAudioFormat_PCM }).unwrap();
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).unwrap();
            reader.SetStreamSelection(stream, true).unwrap();
            if reader.SetCurrentMediaType(stream, None, &want).is_err() {
                // HDR decodes to ten bits.
                want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_P010).unwrap();
                reader.SetCurrentMediaType(stream, None, &want).unwrap();
                println!("  ten bits");
            }
            if video {
                let n = |k: &windows::core::GUID| native.GetUINT32(k).unwrap_or(0);
                let color = [&MF_MT_VIDEO_PRIMARIES, &MF_MT_TRANSFER_FUNCTION, &MF_MT_YUV_MATRIX, &MF_MT_VIDEO_NOMINAL_RANGE];
                println!("  colors {:?}, peak {}, content {}", color.map(&n), n(&MF_MT_MAX_MASTERING_LUMINANCE), n(&MF_MT_MAX_LUMINANCE_LEVEL));
            }
            // Streams share one position, and the previous one was read to the end.
            reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &PROPVARIANT::from(0i64)).unwrap();
            let (mut n, mut first, mut last, mut end, mut worst) = (0u32, None, 0i64, 0i64, 0i64);
            loop {
                let (mut flags, mut time, mut sample) = (0u32, 0, None);
                reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).unwrap();
                if let Some(s) = sample {
                    if first.is_some() {
                        worst = worst.max(time - last);
                        if video && (time - last > 250_000 && std::env::var_os("GAPS").is_some() || time <= last) {
                            println!("    frame {n}: {:.4}s follows {:.4}s", time as f64 / 1e7, last as f64 / 1e7);
                        }
                    }
                    first.get_or_insert(time);
                    n += 1;
                    last = time;
                    end = time + s.GetSampleDuration().unwrap_or(0);
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
            }
            let size = native.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            // The part of each picture a player shows: offset (4 bytes each way), then size.
            let mut shown = [0u8; 16];
            if video && let Ok(now) = reader.GetCurrentMediaType(stream) {
                let _ = now.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut shown, None);
                let n = |i: usize| i32::from_le_bytes(shown[i..i + 4].try_into().unwrap());
                println!("  shows {}x{}", n(8), n(12));
            }
            println!(
                "  {}: {n} decoded, {}x{}, starts {:.3}s, ends {:.3}s, longest gap {:.2} ms",
                if video { "video" } else { "audio" },
                size >> 32,
                size as u32,
                first.unwrap_or(0) as f64 / 1e7,
                end as f64 / 1e7,
                worst as f64 / 1e4
            );
        }
        println!("  {:.1} MB", std::fs::metadata(path).unwrap().len() as f64 / 1e6);
    }
}
