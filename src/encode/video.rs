//! Hardware video encoding.
//!
//! NVIDIA cards are driven directly, which offers every quality setting. Other cards go through
//! Media Foundation. Either way frames stay in GPU memory and a thread sleeps between them.

use super::nvenc::{self, Nvenc};
use crate::{
    engine::compositor::Nv12Target,
    gpu::Gpu,
    model::{Codec, ColorSpace, Profile, Rate, VideoSettings},
};
use std::{
    collections::VecDeque,
    mem::ManuallyDrop,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};
use windows::{
    Win32::{
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dxgi::{DXGI_ADAPTER_DESC, IDXGIDevice},
        },
        Media::MediaFoundation::*,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree},
            Variant::VARIANT,
        },
    },
    core::{GUID, Interface, Result},
};

pub struct EncodedFrame {
    /// Annex B access unit.
    pub data: Arc<Vec<u8>>,
    pub pts: i64,
    /// When to decode it. Earlier than `pts` for streams with B-frames.
    pub dts: i64,
    pub key: bool,
}

enum Msg {
    Frame(Input),
    Bitrate(u32),
    NeedInput,
    HaveOutput,
    Drained,
    Finish,
}

struct Input {
    target: Arc<Nv12Target>,
    pts: i64,
    duration: i64,
    key: bool,
}

pub struct VideoEncoder {
    tx: Sender<Msg>,
    in_flight: Arc<AtomicUsize>,
    failed: Arc<AtomicBool>,
    delay: usize,
    /// Why the direct path was not used, if it should have been.
    pub warning: Option<String>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Moves a COM pointer to the thread that will own it. Media Foundation transforms and event
/// queues are free-threaded, but the bindings do not mark them so.
struct Handoff<T>(T);
unsafe impl<T> Send for Handoff<T> {}
impl<T> Handoff<T> {
    fn take(self) -> T {
        self.0
    }
}

const NVIDIA: u32 = 0x10de;
/// Frames left in the NVIDIA encoder before the oldest is collected.
const IN_HARDWARE: usize = 3;

fn adapter(gpu: &Gpu) -> Result<DXGI_ADAPTER_DESC> {
    unsafe { gpu.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc() }
}

impl VideoEncoder {
    pub fn start(
        gpu: &Gpu,
        v: &VideoSettings,
        sink: impl FnMut(EncodedFrame) + Send + 'static,
    ) -> std::result::Result<Self, String> {
        let mut warning = None;
        if adapter(gpu).is_ok_and(|a| a.VendorId == NVIDIA) && nvenc::available() {
            match Nvenc::open(gpu, v) {
                Ok(n) => return Ok(Self::direct(n, sink)),
                Err(e) => warning = Some(e),
            }
        }
        if v.rate() == Rate::Lossless {
            return Err(warning.unwrap_or("Lossless recording needs an NVIDIA card".into()));
        }
        let mut e = Self::media_foundation(gpu, v, sink).map_err(|e| e.message())?;
        e.warning = warning;
        Ok(e)
    }

    fn direct(mut n: Nvenc, mut sink: impl FnMut(EncodedFrame) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let in_flight = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let delay = n.delay() + IN_HARDWARE;
        let (count, f) = (in_flight.clone(), failed.clone());
        let mut work = move || -> std::result::Result<(), String> {
            let mut take = |n: &mut Nvenc| -> std::result::Result<(), String> {
                sink(n.receive()?);
                count.fetch_sub(1, Relaxed);
                Ok(())
            };
            while let Ok(m) = rx.recv() {
                let f = match m {
                    Msg::Frame(f) => f,
                    Msg::Bitrate(kbps) => {
                        // The old bitrate goes on if this fails, which is no reason to stop.
                        let _ = n.set_bitrate(kbps);
                        continue;
                    }
                    _ => break,
                };
                if !n.has_room() {
                    take(&mut n)?;
                }
                n.submit(f.target, f.pts, f.duration, f.key)?;
                // Collecting a little late means the hardware is already done and nobody waits.
                while n.ready() >= IN_HARDWARE {
                    take(&mut n)?;
                }
            }
            n.finish()?;
            while n.ready() > 0 {
                take(&mut n)?;
            }
            Ok(())
        };
        let thread = std::thread::Builder::new()
            .name("video encoder".into())
            .spawn(move || {
                if let Err(e) = work() {
                    eprintln!("{e}");
                    f.store(true, Relaxed);
                }
            })
            .expect("spawn encoder thread");
        Self { tx, in_flight, failed, delay, warning: None, thread: Some(thread) }
    }

    fn media_foundation(
        gpu: &Gpu,
        v: &VideoSettings,
        sink: impl FnMut(EncodedFrame) + Send + 'static,
    ) -> Result<Self> {
        let mft = open(gpu, v)?;

        let events: IMFMediaEventGenerator = mft.cast()?;
        let (tx, rx) = channel();
        let in_flight = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(AtomicBool::new(false));

        let pump = Handoff(events);
        let pump_tx = tx.clone();
        std::thread::Builder::new()
            .name("encoder events".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let events = pump.take();
                // Ends when the encoder shuts down and the call returns an error.
                while let Ok(e) = unsafe { events.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0)) } {
                    #[allow(non_upper_case_globals)]
                    let msg = match unsafe { e.GetType() }.map(|t| MF_EVENT_TYPE(t as i32)) {
                        Ok(METransformNeedInput) => Msg::NeedInput,
                        Ok(METransformHaveOutput) => Msg::HaveOutput,
                        Ok(METransformDrainComplete) => Msg::Drained,
                        _ => continue,
                    };
                    if pump_tx.send(msg).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn encoder event thread");

        let owned = Handoff(mft);
        let (n, f) = (in_flight.clone(), failed.clone());
        let thread = std::thread::Builder::new()
            .name("video encoder".into())
            .spawn(move || {
                let mft = owned.take();
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                if work(&mft, rx, &n, sink).is_err() {
                    f.store(true, Relaxed);
                }
                unsafe {
                    let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                    if let Ok(s) = mft.cast::<IMFShutdown>() {
                        let _ = s.Shutdown();
                    }
                }
            })
            .expect("spawn encoder thread");
        Ok(Self { tx, in_flight, failed, delay: 0, warning: None, thread: Some(thread) })
    }

    /// Queues a frame, optionally as a keyframe. The texture must not be drawn to until its `Arc`
    /// is released.
    pub fn submit(&self, target: Arc<Nv12Target>, pts: i64, duration: i64, key: bool) {
        self.in_flight.fetch_add(1, Relaxed);
        let _ = self.tx.send(Msg::Frame(Input { target, pts, duration, key }));
    }

    /// Changes a constant bitrate on the fly.
    pub fn set_bitrate(&self, kbps: u32) {
        let _ = self.tx.send(Msg::Bitrate(kbps));
    }

    /// Frames handed over but not yet encoded.
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Relaxed)
    }

    /// Frames the encoder holds on to while it works, on top of the usual few.
    pub fn delay(&self) -> usize {
        self.delay
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Relaxed)
    }
}

impl Drop for VideoEncoder {
    /// Encodes what is queued, then stops.
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Finish);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn pack(hi: u32, lo: u32) -> u64 {
    (hi as u64) << 32 | lo as u64
}

fn open(gpu: &Gpu, v: &VideoSettings) -> Result<IMFTransform> {
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let subtype = match v.codec {
            Codec::H264 => MFVideoFormat_H264,
            Codec::Hevc => MFVideoFormat_HEVC,
        };
        let raw = if v.color_space.hdr() { MFVideoFormat_P010 } else { MFVideoFormat_NV12 };
        let info = |guid| MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: guid };
        // Only encoders on the GPU that owns our textures, which matters on laptops with two.
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.unwrap();
        let luid = adapter(gpu)?.AdapterLuid;
        let luid = std::slice::from_raw_parts(&luid as *const _ as *const u8, size_of_val(&luid));
        attributes.SetBlob(&MFT_ENUM_ADAPTER_LUID, luid)?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&info(raw)),
            Some(&info(subtype)),
            &attributes,
            &mut list,
            &mut count,
        )?;
        let found: Vec<IMFActivate> = (0..count as usize).filter_map(|i| std::ptr::read(list.add(i))).collect();
        CoTaskMemFree(Some(list as _));

        let mut last = windows::core::Error::from(MF_E_TOPO_CODEC_NOT_FOUND);
        for activate in found {
            match activate.ActivateObject::<IMFTransform>().and_then(|m| configure(gpu, v, &m, subtype, raw).map(|_| m)) {
                Ok(m) => return Ok(m),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

unsafe fn configure(gpu: &Gpu, v: &VideoSettings, mft: &IMFTransform, subtype: GUID, raw: GUID) -> Result<()> {
    unsafe {
        let a = mft.GetAttributes()?;
        a.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.unwrap();
        manager.ResetDevice(&gpu.device, token)?;
        mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;

        let bps = v.bitrate_kbps().saturating_mul(1000);
        let codec: ICodecAPI = mft.cast()?;
        // Encoders differ in what they support, and each has a sane default for what they do not.
        let set = |key: &GUID, value: VARIANT| {
            let _ = codec.SetValue(key, &value);
        };
        let mode = match v.rate() {
            Rate::Constant => eAVEncCommonRateControlMode_CBR,
            Rate::Fixed | Rate::Lossless => eAVEncCommonRateControlMode_Quality,
            Rate::Variable | Rate::Target => eAVEncCommonRateControlMode_PeakConstrainedVBR,
        };
        set(&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(mode.0 as u32));
        if v.rate() == Rate::Fixed {
            set(&CODECAPI_AVEncVideoEncodeQP, VARIANT::from(v.level as u64));
        }
        set(&CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(bps));
        set(&CODECAPI_AVEncCommonMaxBitRate, VARIANT::from(v.peak_kbps().saturating_mul(1000)));
        set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(v.keyframe_interval()));
        set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));

        let base = |sub: &GUID| -> Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, sub)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pack(v.width, v.height))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pack(v.fps.num, v.fps.den))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            let (primaries, transfer, matrix) = match v.color_space {
                ColorSpace::Rec709 => (MFVideoPrimaries_BT709, MFVideoTransFunc_709, MFVideoTransferMatrix_BT709),
                ColorSpace::Pq => (MFVideoPrimaries_BT2020, MFVideoTransFunc_2084, MFVideoTransferMatrix_BT2020_10),
                ColorSpace::Hlg => (MFVideoPrimaries_BT2020, MFVideoTransFunc_HLG, MFVideoTransferMatrix_BT2020_10),
                ColorSpace::Rec601 => (MFVideoPrimaries_SMPTE170M, MFVideoTransFunc_709, MFVideoTransferMatrix_BT601),
            };
            let range = if v.full_range { MFNominalRange_0_255 } else { MFNominalRange_16_235 };
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, primaries.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, transfer.0 as u32)?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, matrix.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, range.0 as u32)?;
            Ok(t)
        };
        let out = base(&subtype)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, bps)?;
        let profile = match v.codec {
            Codec::H264 => match v.profile {
                Profile::High => eAVEncH264VProfile_High.0,
                Profile::Main => eAVEncH264VProfile_Main.0,
                Profile::Baseline => eAVEncH264VProfile_Base.0,
            },
            Codec::Hevc if v.color_space.hdr() => eAVEncH265VProfile_Main_420_10.0,
            Codec::Hevc => eAVEncH265VProfile_Main_420_8.0,
        };
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, profile as u32)?;
        mft.SetOutputType(0, &out, 0)?;
        mft.SetInputType(0, &base(&raw)?, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
    }
}

fn work(
    mft: &IMFTransform,
    rx: Receiver<Msg>,
    in_flight: &AtomicUsize,
    mut sink: impl FnMut(EncodedFrame),
) -> Result<()> {
    let codec: ICodecAPI = mft.cast()?;
    let mut waiting: VecDeque<Input> = VecDeque::new();
    // Textures the encoder may still be reading. One output comes back per input, in order.
    let mut busy: VecDeque<Arc<Nv12Target>> = VecDeque::new();
    let (mut wanted, mut finishing, mut draining) = (0u32, false, false);
    loop {
        let msg = if finishing {
            // A driver that stops answering must not hang the app.
            match rx.recv_timeout(Duration::from_secs(3)) {
                Ok(m) => m,
                Err(_) => return Ok(()),
            }
        } else {
            match rx.recv() {
                Ok(m) => m,
                Err(_) => return Ok(()),
            }
        };
        match msg {
            Msg::Frame(f) => waiting.push_back(f),
            Msg::Bitrate(kbps) => unsafe {
                // Not every card can, and then the old one stays.
                for key in [&CODECAPI_AVEncCommonMeanBitRate, &CODECAPI_AVEncCommonMaxBitRate] {
                    let _ = codec.SetValue(key, &VARIANT::from(kbps * 1000));
                }
            },
            Msg::NeedInput => wanted += 1,
            Msg::Finish => finishing = true,
            Msg::Drained => return Ok(()),
            Msg::HaveOutput => {
                if let Some(frame) = unsafe { output(mft)? } {
                    busy.pop_front();
                    in_flight.fetch_sub(1, Relaxed);
                    sink(frame);
                }
            }
        }
        while wanted > 0 {
            let Some(f) = waiting.pop_front() else { break };
            wanted -= 1;
            unsafe {
                if f.key {
                    // Applies to the next frame going in.
                    let _ = codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
                }
                input(mft, &f)?;
            }
            busy.push_back(f.target);
        }
        if finishing && waiting.is_empty() && !draining {
            draining = true;
            unsafe {
                mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
                mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
            }
        }
    }
}

unsafe fn input(mft: &IMFTransform, f: &Input) -> Result<()> {
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &f.target.texture, 0, false)?;
        buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(f.pts)?;
        sample.SetSampleDuration(f.duration)?;
        mft.ProcessInput(0, &sample, 0)
    }
}

unsafe fn output(mft: &IMFTransform) -> Result<Option<EncodedFrame>> {
    unsafe {
        let info = mft.GetOutputStreamInfo(0)?;
        let provides = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32
            != 0;
        let ours = if provides {
            None
        } else {
            let s = MFCreateSample()?;
            s.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1 << 20))?)?;
            Some(s)
        };
        let mut data = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(ours), ..Default::default() }];
        let mut status = 0;
        let result = mft.ProcessOutput(0, &mut data, &mut status);
        let [d] = data;
        let sample = ManuallyDrop::into_inner(d.pSample);
        drop(ManuallyDrop::into_inner(d.pEvents));
        match result {
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                mft.SetOutputType(0, &mft.GetOutputAvailableType(0, 0)?, 0)?;
                return Ok(None);
            }
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
            r => r?,
        }
        let Some(sample) = sample else { return Ok(None) };
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut p, None, Some(&mut len))?;
        let data = std::slice::from_raw_parts(p, len as usize).to_vec();
        buffer.Unlock()?;
        let pts = sample.GetSampleTime()?;
        Ok(Some(EncodedFrame {
            data: Arc::new(data),
            pts,
            dts: pts,
            key: sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0,
        }))
    }
}
