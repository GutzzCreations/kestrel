//! AAC-LC encoding, with the encoder built into Windows as far as it goes and our own past that.

use super::{aac_high::HighEncoder, ring::Stereo};
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::*},
    core::Result,
};

pub const FRAME: usize = 1024;

/// The bitrates on offer.
pub const BITRATES: [u32; 6] = [96, 128, 160, 192, 256, 320];

pub enum Encoder {
    Windows(Windows),
    High(Box<HighEncoder>),
}

impl Encoder {
    /// Stereo at 44.1 or 48 kHz.
    pub fn new(kbps: u32, rate: u32) -> Result<Self> {
        Ok(if kbps > 192 { Self::High(Box::new(HighEncoder::new(kbps, rate))) } else { Self::Windows(Windows::new(kbps, rate)?) })
    }

    /// Encodes one frame of 1024 samples, passing each finished AAC frame to `sink`.
    pub fn encode(&mut self, pcm: &[Stereo; FRAME], mut sink: impl FnMut(&[u8])) -> Result<()> {
        match self {
            Self::High(e) => e.encode(pcm, sink),
            Self::Windows(e) => return e.encode(&pcm.map(|s| s.map(|v| (v * 32767.0) as i16)), &mut sink),
        }
        Ok(())
    }
}

pub struct Windows {
    mft: IMFTransform,
    out: IMFSample,
    time: i64,
}

impl Windows {
    /// `kbps` is 96, 128, 160 or 192.
    fn new(kbps: u32, rate: u32) -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let mft: IMFTransform = CoCreateInstance(&AACMFTEncoder, None, CLSCTX_INPROC_SERVER)?;
            let base = |sub| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                Ok(t)
            };
            let input = base(&MFAudioFormat_PCM)?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 4)?;
            mft.SetInputType(0, &input, 0)?;
            let output = base(&MFAudioFormat_AAC)?;
            output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, kbps * 125)?;
            output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            mft.SetOutputType(0, &output, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            let out = MFCreateSample()?;
            out.AddBuffer(&MFCreateMemoryBuffer(mft.GetOutputStreamInfo(0)?.cbSize.max(8192))?)?;
            Ok(Self { mft, out, time: 0 })
        }
    }

    fn encode(&mut self, pcm: &[[i16; 2]; FRAME], mut sink: impl FnMut(&[u8])) -> Result<()> {
        unsafe {
            let bytes: &[u8] = bytemuck::cast_slice(pcm);
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut p = std::ptr::null_mut();
            buffer.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            // The encoder insists on timestamps. Real ones are assigned by the mixer.
            let next = self.time + FRAME as i64;
            sample.SetSampleTime(super::to_ticks(self.time))?;
            sample.SetSampleDuration(super::to_ticks(next) - super::to_ticks(self.time))?;
            self.time = next;
            self.mft.ProcessInput(0, &sample, 0)?;
            loop {
                let mut data = [MFT_OUTPUT_DATA_BUFFER {
                    pSample: std::mem::ManuallyDrop::new(Some(self.out.clone())),
                    ..Default::default()
                }];
                let mut status = 0;
                let result = self.mft.ProcessOutput(0, &mut data, &mut status);
                let [mut d] = data;
                std::mem::ManuallyDrop::drop(&mut d.pSample);
                std::mem::ManuallyDrop::drop(&mut d.pEvents);
                match result {
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                    r => r?,
                }
                let buffer = self.out.GetBufferByIndex(0)?;
                let (mut p, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut p, None, Some(&mut len))?;
                if len > 0 {
                    sink(std::slice::from_raw_parts(p, len as usize));
                }
                buffer.Unlock()?;
                buffer.SetCurrentLength(0)?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' encoder drops its own priming frame, so packet `n` decodes to input block `n`.
    /// Chromium's decoder agrees. If this ever changes, audio would drift out of sync.
    #[test]
    fn encoding_adds_no_delay() {
        const AT: usize = 20 * FRAME + 300;
        for kbps in [192, 320] {
            let mut e = Encoder::new(kbps, 48_000).unwrap();
            let mut frames: Vec<Vec<u8>> = Vec::new();
            for f in 0..40 {
                let pcm = std::array::from_fn(|i| if f * FRAME + i == AT { [0.9; 2] } else { [0.0; 2] });
                e.encode(&pcm, |d| frames.push(d.to_vec())).unwrap();
            }
            let (start, pcm) = decode(&frames);
            let peak = (0..pcm.len()).max_by_key(|i| pcm[*i][0].unsigned_abs()).unwrap();
            // Positions count from the first packet, using the timestamps the decoder reports.
            assert_eq!(start + peak as i64 - AT as i64, 0, "{kbps} kbps");
        }
    }

    /// Compares how close the decoded sound is to the original, for sounds an encoder may trip over.
    #[test]
    fn our_encoder_beats_the_one_in_windows() {
        let mut seed = 7u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        let tone = |i: usize, hz: f32| (i as f32 * hz / 48_000.0 * std::f32::consts::TAU).sin();
        type Sound<'a> = Box<dyn FnMut(usize) -> Stereo + 'a>;
        let mut sounds: Vec<(&str, Sound)> = vec![
            ("tone", Box::new(|i| [tone(i % 48_000, 440.0) * 0.9; 2])),
            ("two ears", Box::new(|i| [tone(i % 48_000, 440.0) * 0.5, tone(i % 48_000, 3000.0) * 0.5])),
            ("opposite", Box::new(|i| [tone(i % 48_000, 700.0) * 0.5, tone(i % 48_000, 700.0) * -0.5])),
            ("square", Box::new(|i| [if i % 218 < 109 { 0.99 } else { -0.99 }; 2])),
            ("clicks", Box::new(|i| [if i % 9_000 < 3 { 0.99 } else { 0.0 }; 2])),
            ("one ear", Box::new(|i| [tone(i % 48_000, 1000.0) * 0.5, 0.0])),
            ("noise", Box::new(|_| [noise() * 0.99, noise() * 0.99])),
            ("silence", Box::new(|_| [0.0; 2])),
            ("broken", Box::new(|i| [if i % 5 == 0 { f32::NAN } else { f32::INFINITY }; 2])),
        ];
        for (name, sound) in &mut sounds {
            let mut windows = 0.0;
            for kbps in [192, 256, 320] {
                let mut e = Encoder::new(kbps, 48_000).unwrap();
                let (mut frames, mut original) = (Vec::new(), Vec::new());
                for f in 0..94 {
                    let pcm: [Stereo; FRAME] = std::array::from_fn(|i| sound(f * FRAME + i));
                    original.extend(pcm);
                    e.encode(&pcm, |d| frames.push(d.to_vec())).unwrap();
                }
                assert!((91..=94).contains(&frames.len()));
                assert!(kbps == 192 || frames.iter().all(|f| f.len() <= 1536), "{name}: a frame is too big");
                let rate = frames.iter().map(Vec::len).sum::<usize>() as f32 * 8.0 / (92.0 * 1024.0 / 48.0);
                assert!(rate < kbps as f32 * 1.03, "{name}: {rate} kbps");
                let (start, out) = decode(&frames);
                assert!(out.len() > 85 * FRAME, "{name}: only {} samples decoded", out.len());
                let (mut signal, mut error) = (0.0, 1e-9);
                for i in 5 * FRAME..80 * FRAME {
                    let (a, b) = (original[i], out[(i as i64 - start) as usize]);
                    for c in 0..2 {
                        signal += (a[c] as f64).powi(2);
                        error += (a[c] as f64 - b[c] as f64 / 32767.0).powi(2);
                    }
                }
                let snr = 10.0 * (signal / error).log10() as f32;
                println!("{name} at {kbps} kbps: {snr:.1} dB, {rate:.0} kbps used");
                if kbps == 192 {
                    windows = snr;
                }
                // Past 55 dB nobody can tell.
                assert!(!snr.is_finite() || snr >= windows.min(55.0) - 0.1, "{name} at {kbps} kbps: {snr} dB");
            }
        }
    }

    fn decode(frames: &[Vec<u8>]) -> (i64, Vec<[i16; 2]>) {
        unsafe {
            let mft: IMFTransform = CoCreateInstance(&CLSID_MSAACDecMFT, None, CLSCTX_INPROC_SERVER).unwrap();
            let t = MFCreateMediaType().unwrap();
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
            t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).unwrap();
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000).unwrap();
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).unwrap();
            t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0).unwrap();
            // HEAACWAVEINFO after its wave header, then the AudioSpecificConfig.
            let mut blob = [0u8; 14];
            blob[2] = 0xfe;
            blob[12..].copy_from_slice(&[0x11, 0x90]);
            t.SetBlob(&MF_MT_USER_DATA, &blob).unwrap();
            mft.SetInputType(0, &t, 0).unwrap();
            let o = (0..).map(|i| mft.GetOutputAvailableType(0, i).unwrap());
            let o = o.into_iter().find(|o| o.GetGUID(&MF_MT_SUBTYPE).unwrap() == MFAudioFormat_PCM).unwrap();
            mft.SetOutputType(0, &o, 0).unwrap();
            let (mut out, mut start) = (Vec::new(), None);
            for (n, f) in frames.iter().enumerate() {
                let b = MFCreateMemoryBuffer(f.len() as u32).unwrap();
                let mut p = std::ptr::null_mut();
                b.Lock(&mut p, None, None).unwrap();
                std::ptr::copy_nonoverlapping(f.as_ptr(), p, f.len());
                b.Unlock().unwrap();
                b.SetCurrentLength(f.len() as u32).unwrap();
                let s = MFCreateSample().unwrap();
                s.AddBuffer(&b).unwrap();
                s.SetSampleTime(crate::audio::to_ticks((n * FRAME) as i64)).unwrap();
                mft.ProcessInput(0, &s, 0).unwrap();
                loop {
                    let s = MFCreateSample().unwrap();
                    s.AddBuffer(&MFCreateMemoryBuffer(1 << 16).unwrap()).unwrap();
                    let mut d = [MFT_OUTPUT_DATA_BUFFER {
                        pSample: std::mem::ManuallyDrop::new(Some(s.clone())),
                        ..Default::default()
                    }];
                    if mft.ProcessOutput(0, &mut d, &mut 0).is_err() {
                        break;
                    }
                    start.get_or_insert(s.GetSampleTime().unwrap());
                    let b = s.GetBufferByIndex(0).unwrap();
                    let (mut p, mut len) = (std::ptr::null_mut(), 0);
                    b.Lock(&mut p, None, Some(&mut len)).unwrap();
                    out.extend_from_slice(std::slice::from_raw_parts(p as *const [i16; 2], len as usize / 4));
                    b.Unlock().unwrap();
                }
            }
            (crate::audio::to_samples(start.unwrap() + 100), out)
        }
    }

    #[test]
    fn one_second_gives_the_expected_frames() {
        for kbps in [96, 192] {
            let mut e = Encoder::new(kbps, 44_100).unwrap();
            let (mut frames, mut bytes) = (0, 0);
            let mut t = 0f32;
            for _ in 0..94 {
                let pcm = std::array::from_fn(|_| {
                    t += 0.0576;
                    [t.sin() * 0.3; 2]
                });
                e.encode(&pcm, |d| {
                    frames += 1;
                    bytes += d.len();
                })
                .unwrap();
            }
            assert!((91..=94).contains(&frames), "{frames}");
            let rate = bytes as f32 * 8.0 / 2.0 / 1000.0;
            assert!(rate < kbps as f32 * 1.2, "{rate} kbps");
        }
    }
}
