//! Webcams through Media Foundation. A thread reads frames and uploads them as NV12.

use super::{Source, Status};
use crate::{
    engine::compositor::{Frame, Mode},
    gpu::Gpu,
};
use parking_lot::Mutex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use windows::{
    Win32::{
        Graphics::{Direct3D11::*, Dxgi::Common::*},
        Media::MediaFoundation::*,
        System::Com::*,
    },
    core::{GUID, HSTRING, PWSTR, Result},
};

#[derive(Clone, Debug, PartialEq)]
pub struct WebcamInfo {
    pub name: String,
    pub link: String,
}

struct Shared {
    stop: AtomicBool,
    latest: Mutex<Option<Frame>>,
    status: Mutex<Status>,
}

pub struct Webcam {
    shared: Arc<Shared>,
    frame: Option<Frame>,
}

impl Webcam {
    pub fn new(gpu: &Gpu, link: String, name: String) -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            latest: Mutex::new(None),
            status: Mutex::new(Status::Starting),
        });
        let (gpu, s) = (gpu.clone(), shared.clone());
        std::thread::Builder::new()
            .name("webcam".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
                }
                while !s.stop.load(Relaxed) {
                    // Runs until the camera is unplugged or taken, then waits for it to return.
                    if run(&gpu, &link, &s).is_err() {
                        *s.status.lock() = Status::Waiting(format!("{name} is unplugged or in use"));
                    }
                    for _ in 0..20 {
                        if !s.stop.load(Relaxed) {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .expect("spawn webcam thread");
        Self { shared, frame: None }
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

impl Source for Webcam {
    fn poll(&mut self) -> bool {
        match self.shared.latest.lock().take() {
            Some(f) => {
                self.frame = Some(f);
                true
            }
            None => false,
        }
    }
    fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }
    fn status(&self) -> Status {
        self.shared.status.lock().clone()
    }
}

fn string_attribute(a: &IMFActivate, key: &GUID) -> String {
    let (mut p, mut n) = (PWSTR::null(), 0);
    unsafe {
        if a.GetAllocatedString(key, &mut p, &mut n).is_err() {
            return String::new();
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, n as usize));
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Lists cameras without turning any of them on.
pub fn list() -> Vec<WebcamInfo> {
    unsafe {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
        let mut attributes = None;
        if MFCreateAttributes(&mut attributes, 1).is_err() {
            return Vec::new();
        }
        let attributes = attributes.unwrap();
        let _ = attributes
            .SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID);
        let (mut found, mut count) = (std::ptr::null_mut(), 0);
        if MFEnumDeviceSources(&attributes, &mut found, &mut count).is_err() || found.is_null() {
            return Vec::new();
        }
        let out = (0..count as usize)
            .filter_map(|i| std::ptr::read(found.add(i)))
            .map(|a| WebcamInfo {
                name: string_attribute(&a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME),
                link: string_attribute(&a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK),
            })
            .collect();
        CoTaskMemFree(Some(found as _));
        out
    }
}

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

fn run(gpu: &Gpu, link: &str, s: &Shared) -> Result<()> {
    const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 2)?;
        let a = a.unwrap();
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        a.SetString(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, &HSTRING::from(link))?;
        let device = MFCreateDeviceSource(&a)?;
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.unwrap();
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromMediaSource(&device, &a)?;

        // Prefer the sharpest mode up to 1080p that still reaches 30 fps.
        let mut best: Option<((bool, u32, u32), IMFMediaType)> = None;
        for i in 0.. {
            let Ok(t) = reader.GetNativeMediaType(STREAM, i) else { break };
            let (w, h) = unpack(t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0));
            let (n, d) = unpack(t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0));
            if w == 0 || h > 1080 {
                continue;
            }
            let fps = n.checked_div(d).unwrap_or(0).min(60);
            let score = (fps >= 29, w * h, fps);
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, t));
            }
        }
        if let Some((_, t)) = &best {
            reader.SetCurrentMediaType(STREAM, None, t)?;
        }
        let want = MFCreateMediaType()?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        reader.SetCurrentMediaType(STREAM, None, &want)?;
        let (w, h) = unpack(reader.GetCurrentMediaType(STREAM)?.GetUINT64(&MF_MT_FRAME_SIZE)?);

        // Three textures: one on screen, one waiting, one being filled.
        let mut ring = Vec::new();
        for _ in 0..3 {
            let tex = gpu.texture((w, h), DXGI_FORMAT_NV12, D3D11_BIND_SHADER_RESOURCE, None)?;
            let size = (w as f32, h as f32);
            let planes =
                [Some(gpu.srv(&tex, Some(DXGI_FORMAT_R8_UNORM))?), Some(gpu.srv(&tex, Some(DXGI_FORMAT_R8G8_UNORM))?)];
            ring.push((tex, Frame { planes, mode: Mode::Nv12, size, texture_size: size, color: [0.0; 4] }));
        }
        let mut n = 0;
        while !s.stop.load(Relaxed) {
            let (mut flags, mut sample) = (0u32, None);
            reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                return Err(MF_E_END_OF_STREAM.into());
            }
            let Some(sample) = sample else { continue };
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut len))?;
            if len >= w * h * 3 / 2 {
                let (tex, frame) = &ring[n % ring.len()];
                gpu.ctx.UpdateSubresource(tex, 0, None, data as _, w, 0);
                *s.latest.lock() = Some(frame.clone());
                *s.status.lock() = Status::Live;
                n += 1;
            }
            buffer.Unlock()?;
        }
        let _ = device.Shutdown();
        Ok(())
    }
}
