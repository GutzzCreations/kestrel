//! Plays chosen channels on a headset, so people can hear their own microphone.

use super::{
    device::{float_stereo, take_string},
    mixer::{Input, apply_gain},
    ring::Stereo,
    to_samples,
};
use crate::engine::clock;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{Media::Audio::*, System::Com::*},
    core::{HSTRING, Interface, Result},
};

/// How far behind real time to read, so the microphone has delivered its samples.
const LATENCY: i64 = 2_400;
/// Sound kept queued on the device.
const QUEUE: u32 = 1_200;

pub struct Monitor {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Monitor {
    pub fn start(device: Option<String>, inputs: Vec<Input>, no_ducking: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = std::thread::Builder::new()
            .name("audio monitor".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                while !s.load(Relaxed) {
                    // Returns when the device disappears or the default device changes.
                    if play(device.as_deref(), &inputs, no_ducking, &s).is_err() && !s.load(Relaxed) {
                        std::thread::park_timeout(Duration::from_secs(1));
                    }
                }
            })
            .expect("spawn monitor thread");
        Self { stop, thread: Some(thread) }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

fn play(id: Option<&str>, inputs: &[Input], no_ducking: bool, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let open = || match id {
            Some(id) => e.GetDevice(&HSTRING::from(id)),
            None => e.GetDefaultAudioEndpoint(eRender, eConsole),
        };
        let device = open()?;
        let current = take_string(device.GetId()?);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &float_stereo().Format, None)?;
        let render: IAudioRenderClient = client.GetService()?;
        if no_ducking && let Ok(session) = client.GetService::<IAudioSessionControl>() {
            let _ = session.cast::<IAudioSessionControl2>().and_then(|s| s.SetDuckingPreference(true));
        }
        client.Start()?;
        let mut pos = to_samples(clock::now()) - LATENCY;
        let mut gains = vec![0.0; inputs.len()];
        let mut raw: Vec<Stereo> = Vec::with_capacity(QUEUE as usize);
        let mut next_check = Instant::now() + Duration::from_secs(1);
        while !stop.load(Relaxed) {
            let n = QUEUE.saturating_sub(client.GetCurrentPadding()?);
            if n > 0 {
                // The device runs on its own clock. Jump when it has wandered off too far.
                let ideal = to_samples(clock::now()) - LATENCY;
                if (pos - ideal).abs() > 2_400 {
                    pos = ideal;
                }
                let out = std::slice::from_raw_parts_mut(render.GetBuffer(n)? as *mut Stereo, n as usize);
                out.fill([0.0; 2]);
                raw.resize(n as usize, [0.0; 2]);
                for (input, gain) in inputs.iter().zip(&mut gains) {
                    input.ring.lock().read(pos, &mut raw);
                    *gain = apply_gain(&mut raw, *gain, input.controls.gain());
                    for (o, r) in out.iter_mut().zip(&raw) {
                        *o = [o[0] + r[0], o[1] + r[1]];
                    }
                }
                render.ReleaseBuffer(n, 0)?;
                pos += n as i64;
            }
            std::thread::sleep(Duration::from_millis(8));
            if Instant::now() >= next_check {
                next_check += Duration::from_secs(1);
                if id.is_none() && take_string(open()?.GetId()?) != current {
                    return Ok(());
                }
            }
        }
        client.Stop()
    }
}
