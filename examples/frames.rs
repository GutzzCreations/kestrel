//! Saves frames of a video that differ from the one before: `frames <video> <out folder> <step seconds>`

use kestrel::gpu::Gpu;
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::*},
    core::HSTRING,
};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let step = (a[2].parse::<f64>().unwrap() * 1e7) as i64;
    let _ = Gpu::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let mut at = None;
        MFCreateAttributes(&mut at, 2).unwrap();
        let at = at.unwrap();
        at.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).unwrap();
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(a[0].as_str()), &at).unwrap();
        let v = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).unwrap();
        reader.SetStreamSelection(v, true).unwrap();
        let want = MFCreateMediaType().unwrap();
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
        want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).unwrap();
        reader.SetCurrentMediaType(v, None, &want).unwrap();
        let size = reader.GetCurrentMediaType(v).unwrap().GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
        let (w, h) = ((size >> 32) as usize, size as u32 as usize);
        println!("{w}x{h}");
        let (mut next, mut old, mut end) = (0i64, Vec::<u8>::new(), 0);
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0, None);
            reader.ReadSample(v, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).unwrap();
            if let Some(s) = sample {
                end = time;
                if time >= next {
                    next = time + step;
                    let b = s.ConvertToContiguousBuffer().unwrap();
                    let (mut p, mut n) = (std::ptr::null_mut(), 0);
                    b.Lock(&mut p, None, Some(&mut n)).unwrap();
                    let px = std::slice::from_raw_parts(p, n as usize).to_vec();
                    b.Unlock().unwrap();
                    // Compare a sparse grid of pixels.
                    let changed = px.iter().step_by(1009).zip(old.iter().step_by(1009)).filter(|(a, b)| a.abs_diff(**b) > 24).count();
                    if old.is_empty() || changed * 100 > px.len() / 1009 {
                        let mut out = b"BM".to_vec();
                        for v in [54 + n, 0, 54, 40, w as u32, (h as u32).wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                            out.extend(v.to_le_bytes());
                        }
                        out.extend(&px);
                        std::fs::write(format!("{}/{:06.2}.bmp", a[1], time as f64 / 1e7), out).unwrap();
                        old = px;
                    }
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        println!("{:.1} s", end as f64 / 1e7);
    }
}
