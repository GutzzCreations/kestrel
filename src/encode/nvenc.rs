//! Direct access to the encoder on NVIDIA cards, for the settings Media Foundation does not offer:
//! presets, tuning, multipass, look-ahead, adaptive quality and B-frames.
//!
//! The driver's library is loaded at run time, so the app starts fine without one. Declarations
//! follow version 12.1 of NVIDIA's `nvEncodeAPI.h` (MIT license), cut down to what is used here.

use super::video::EncodedFrame;
use crate::{
    engine::compositor::Nv12Target,
    gpu::Gpu,
    model::{Codec, ColorSpace, Multipass, Profile, Rate, Tuning, VideoSettings, encoder_options},
};
use std::{
    collections::{HashMap, VecDeque},
    ffi::c_void,
    mem::zeroed,
    ptr::null_mut,
    sync::{Arc, OnceLock},
};
use windows::{
    Win32::{
        Graphics::Direct3D11::ID3D11Texture2D,
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{GUID, Interface, s, w},
};

const API: u32 = 12 | 1 << 24;
const fn version(n: u32) -> u32 {
    API | n << 16 | 7 << 28
}
const TOP: u32 = 1 << 31;

const H264: GUID = GUID::from_u128(0x6bc82762_4e63_4ca4_aa85_1e50f321f6bf);
const HEVC: GUID = GUID::from_u128(0x790cdc88_4522_4d7b_9425_bda9975f7603);
const H264_BASELINE: GUID = GUID::from_u128(0x0727bcaa_78c4_4c83_8c2f_ef3dff267c6a);
const H264_MAIN: GUID = GUID::from_u128(0x60b5c1d4_67fe_4790_94d5_c4726d7b6e6d);
const H264_HIGH: GUID = GUID::from_u128(0xe7cbc309_4f7a_4b89_af2a_d537c92be310);
const HEVC_MAIN: GUID = GUID::from_u128(0xb514c39a_b55b_40fa_878f_f1253b4dfdec);
const HEVC_MAIN10: GUID = GUID::from_u128(0xfa4d2b6c_3a5b_411a_8018_0a3f5e3c9be5);
const PRESETS: [GUID; 7] = [
    GUID::from_u128(0xfc0a8d3e_45f8_4cf8_80c7_298871590ebf),
    GUID::from_u128(0xf581cfb8_88d6_4381_93f0_df13f9c27dab),
    GUID::from_u128(0x36850110_3a07_441f_94d5_3670631f91f6),
    GUID::from_u128(0x90a7b826_df06_4862_b9d2_cd6d73a08681),
    GUID::from_u128(0x21c6e6b4_297a_4cba_998f_b6cbde72ade3),
    GUID::from_u128(0x8e75c279_6299_4ab6_8302_0b215a335cf5),
    GUID::from_u128(0x84848c12_6f71_4c13_931b_53e283f57974),
];

const NV12: u32 = 1;
const P010: u32 = 0x10000;
const NEED_MORE_INPUT: u32 = 17;
const FORCE_IDR: u32 = 2;
const OUTPUT_HEADERS: u32 = 4;
const END_OF_STREAM: u32 = 8;
const PIC_IDR: u32 = 3;
const RC_CONSTANT_QP: u32 = 0;
const RC_VARIABLE: u32 = 1;
const RC_CONSTANT: u32 = 2;
const CAP_MAX_B_FRAMES: u32 = 0;
const CAP_LOSSLESS: u32 = 34;
const CAP_LOOK_AHEAD: u32 = 37;
const CAP_TEMPORAL_AQ: u32 = 38;
const CAP_TEN_BIT: u32 = 39;
const CAP_B_REFERENCE: u32 = 43;
/// Frames the encoder looks at before deciding, when look-ahead is on.
const LOOK_AHEAD: u32 = 16;
/// Frames in the hardware at once. More only adds delay.
const DEPTH: usize = 4;

type Ptr = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct RateControl {
    version: u32,
    mode: u32,
    /// For P, B and I frames.
    qp: [u32; 3],
    average: u32,
    max: u32,
    buffer: u32,
    initial_delay: u32,
    flags: u32,
    other_qps: [u32; 9],
    temporal_mask: u32,
    temporal_qp: [u8; 8],
    target_quality: u8,
    target_quality_fraction: u8,
    look_ahead: u16,
    offsets: [i8; 4],
    qp_map_mode: u32,
    multi_pass: u32,
    alpha_ratio: u32,
    chroma_offsets: [i8; 2],
    reserved2: u16,
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vui {
    overscan: [u32; 2],
    signal_present: u32,
    format: u32,
    full_range: u32,
    color_present: u32,
    primaries: u32,
    transfer: u32,
    matrix: u32,
    rest: [u32; 19],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct H264Config {
    flags: u32,
    level: u32,
    idr_period: u32,
    middle: [u32; 15],
    vui: Vui,
    ltr: [u32; 2],
    chroma: u32,
    layers: u32,
    b_reference: u32,
    refs: [u32; 2],
    reserved1: [u32; 267],
    reserved2: [Ptr; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HevcConfig {
    level: u32,
    tier: u32,
    block_sizes: [u32; 2],
    flags: u32,
    idr_period: u32,
    middle: [u32; 10],
    vui: Vui,
    ltr_trust: u32,
    b_reference: u32,
    refs: [u32; 2],
    reserved1: [u32; 214],
    reserved2: [Ptr; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
union CodecConfig {
    h264: H264Config,
    hevc: HevcConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Config {
    version: u32,
    profile: GUID,
    gop: u32,
    /// Distance between P-frames: one more than the number of B-frames.
    p_interval: i32,
    mono: u32,
    field_mode: u32,
    mv_precision: u32,
    rate: RateControl,
    codec: CodecConfig,
    reserved: [u32; 278],
    reserved2: [Ptr; 64],
}

#[repr(C)]
struct PresetConfig {
    version: u32,
    config: Config,
    reserved1: [u32; 255],
    reserved2: [Ptr; 64],
}

#[repr(C)]
struct Initialize {
    version: u32,
    codec: GUID,
    preset: GUID,
    size: [u32; 2],
    aspect: [u32; 2],
    fps: [u32; 2],
    asynchronous: u32,
    /// Lets the encoder choose frame types.
    decide_types: u32,
    flags: u32,
    private_size: u32,
    private: Ptr,
    config: *mut Config,
    max_size: [u32; 2],
    motion_hints: [[u32; 4]; 2],
    tuning: u32,
    format: u32,
    state_buffers: u32,
    stats_level: u32,
    reserved: [u32; 285],
    reserved2: [Ptr; 64],
}

#[repr(C)]
struct Picture {
    version: u32,
    size: [u32; 2],
    pitch: u32,
    flags: u32,
    index: u32,
    time: u64,
    duration: u64,
    input: Ptr,
    output: Ptr,
    event: Ptr,
    format: u32,
    structure: u32,
    kind: u32,
    codec: CodecPicture,
    motion_hints: [[u32; 4]; 2],
    external_hints: Ptr,
    reserved1: [u32; 6],
    reserved2: [Ptr; 2],
    qp_map: Ptr,
    qp_map_size: u32,
    bits: u32,
    ref_distance: [u16; 2],
    alpha: Ptr,
    sb_hints: Ptr,
    sb_hint_count: u32,
    state_index: u32,
    recon: Ptr,
    reserved3: [u32; 284],
    reserved4: [Ptr; 57],
}

#[repr(C, align(8))]
struct CodecPicture([u8; 1552]);

#[repr(C)]
struct Lock {
    version: u32,
    flags: u32,
    output: Ptr,
    slices: Ptr,
    index: u32,
    status: u32,
    slice_count: u32,
    size: u32,
    time: u64,
    duration: u64,
    data: Ptr,
    kind: u32,
    structure: u32,
    stats: [u32; 11],
    stats_ptr: Ptr,
    display_index: u32,
    reserved1: [u32; 220],
    reserved2: [Ptr; 63],
    internal: [u32; 8],
}

#[repr(C)]
struct Register {
    version: u32,
    kind: u32,
    size: [u32; 2],
    pitch: u32,
    sub_resource: u32,
    resource: Ptr,
    registered: Ptr,
    format: u32,
    usage: u32,
    fence: Ptr,
    chroma_offset: [u32; 2],
    reserved1: [u32; 245],
    reserved2: [Ptr; 61],
}

#[repr(C)]
struct Map {
    version: u32,
    sub_resource: u32,
    input: Ptr,
    registered: Ptr,
    mapped: Ptr,
    format: u32,
    reserved1: [u32; 251],
    reserved2: [Ptr; 63],
}

#[repr(C)]
struct CreateBitstream {
    version: u32,
    size: u32,
    heap: u32,
    reserved: u32,
    buffer: Ptr,
    pointer: Ptr,
    reserved1: [u32; 58],
    reserved2: [Ptr; 64],
}

#[repr(C)]
struct OpenSession {
    version: u32,
    kind: u32,
    device: Ptr,
    reserved: Ptr,
    api: u32,
    reserved1: [u32; 253],
    reserved2: [Ptr; 64],
}

#[repr(C)]
struct Caps {
    version: u32,
    query: u32,
    reserved: [u32; 62],
}

type Status = u32;
type Call<T> = unsafe extern "C" fn(Ptr, T) -> Status;

#[repr(C)]
struct Reconfigure {
    version: u32,
    initialize: Initialize,
    /// Start over, and begin with a keyframe.
    flags: u32,
}

#[repr(C)]
struct Functions {
    version: u32,
    reserved: u32,
    before_caps: [Ptr; 7],
    caps: unsafe extern "C" fn(Ptr, GUID, *mut Caps, *mut i32) -> Status,
    before_initialize: [Ptr; 3],
    initialize: Call<*mut Initialize>,
    input_buffers: [Ptr; 2],
    create_bitstream: Call<*mut CreateBitstream>,
    destroy_bitstream: Call<Ptr>,
    encode: Call<*mut Picture>,
    lock: Call<*mut Lock>,
    unlock: Call<Ptr>,
    before_map: [Ptr; 6],
    map: Call<*mut Map>,
    unmap: Call<Ptr>,
    destroy: unsafe extern "C" fn(Ptr) -> Status,
    invalidate: Ptr,
    open: unsafe extern "C" fn(*mut OpenSession, *mut Ptr) -> Status,
    register: Call<*mut Register>,
    unregister: Call<Ptr>,
    reconfigure: Call<*mut Reconfigure>,
    before_error: [Ptr; 4],
    last_error: unsafe extern "C" fn(Ptr) -> *const i8,
    streams: Ptr,
    preset_config: unsafe extern "C" fn(Ptr, GUID, GUID, u32, *mut PresetConfig) -> Status,
    after: [Ptr; 3],
    reserved2: [Ptr; 275],
}

// The sizes NVIDIA's header gives. A wrong field above would show up here.
const _: () = {
    assert!(size_of::<RateControl>() == 128);
    assert!(size_of::<Vui>() == 112);
    assert!(size_of::<H264Config>() == 1792);
    assert!(size_of::<HevcConfig>() == 1560);
    assert!(size_of::<Config>() == 3584);
    assert!(size_of::<PresetConfig>() == 5128);
    assert!(size_of::<Initialize>() == 1808);
    assert!(size_of::<Picture>() == 3360);
    assert!(size_of::<Reconfigure>() == 1824);
    assert!(size_of::<Lock>() == 1552);
    assert!(size_of::<Register>() == 1536);
    assert!(size_of::<Map>() == 1544);
    assert!(size_of::<CreateBitstream>() == 776);
    assert!(size_of::<OpenSession>() == 1552);
    assert!(size_of::<Caps>() == 256);
    assert!(size_of::<Functions>() == 2552);
};

struct Library(Functions);
// Plain function pointers into a library that is never unloaded.
unsafe impl Send for Library {}
unsafe impl Sync for Library {}

fn library() -> Option<&'static Functions> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let load = || unsafe {
        let module = LoadLibraryExW(w!("nvEncodeAPI64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let newest = GetProcAddress(module, s!("NvEncodeAPIGetMaxSupportedVersion"))?;
        let newest: unsafe extern "C" fn(*mut u32) -> Status = std::mem::transmute(newest);
        let mut v = 0;
        // Reported as major << 4 | minor.
        if newest(&mut v) != 0 || v < (12 << 4 | 1) {
            return None;
        }
        let create = GetProcAddress(module, s!("NvEncodeAPICreateInstance"))?;
        let create: unsafe extern "C" fn(*mut Functions) -> Status = std::mem::transmute(create);
        // The table holds plain pointers until the driver has filled it in.
        let mut table = std::mem::MaybeUninit::<Functions>::zeroed();
        (*table.as_mut_ptr()).version = version(2);
        if create(table.as_mut_ptr()) != 0 {
            return None;
        }
        Some(Library(table.assume_init()))
    };
    LIBRARY.get_or_init(load).as_ref().map(|l| &l.0)
}

/// Whether this PC has an NVIDIA encoder recent enough to use directly.
pub fn available() -> bool {
    library().is_some()
}

struct Texture {
    /// Keeps the texture alive while the encoder knows it.
    _texture: ID3D11Texture2D,
    registered: Ptr,
    mapped: Ptr,
    /// Frames in the encoder that use this texture.
    uses: usize,
}

struct Pending {
    output: Ptr,
    target: Arc<Nv12Target>,
}

pub struct Nvenc {
    f: &'static Functions,
    session: Ptr,
    size: [u32; 2],
    format: u32,
    textures: HashMap<usize, Texture>,
    free: Vec<Ptr>,
    /// Frames handed in, oldest first. Outputs come back in this order too.
    pending: VecDeque<Pending>,
    /// How many of `pending` the encoder has promised to finish.
    ready: usize,
    /// Presentation times that will serve as decode times.
    times: VecDeque<i64>,
    b_frames: usize,
    look_ahead: usize,
    index: u32,
    /// Kept to change the bitrate later.
    setup: Option<(Box<Initialize>, Box<Config>)>,
}

// Used by one thread at a time. NVENC sessions may move between threads.
unsafe impl Send for Nvenc {}

impl Nvenc {
    pub fn open(gpu: &Gpu, v: &VideoSettings) -> Result<Self, String> {
        let f = library().ok_or("No NVIDIA encoder")?;
        unsafe {
            let mut p: OpenSession = zeroed();
            (p.version, p.api, p.device) = (version(1), API, gpu.device.as_raw());
            let mut session = null_mut();
            let status = (f.open)(&mut p, &mut session);
            let mut e = Self {
                f,
                session,
                size: [v.width, v.height],
                format: if v.color_space.hdr() { P010 } else { NV12 },
                textures: HashMap::new(),
                free: Vec::new(),
                pending: VecDeque::new(),
                ready: 0,
                times: VecDeque::new(),
                b_frames: 0,
                look_ahead: 0,
                index: 0,
                setup: None,
            };
            e.check(status, "open")?;
            e.configure(v)?;
            Ok(e)
        }
    }

    /// Frames the encoder holds on to before the first one comes out.
    pub fn delay(&self) -> usize {
        self.b_frames + self.look_ahead
    }

    fn check(&self, status: Status, what: &str) -> Result<(), String> {
        if status == 0 {
            return Ok(());
        }
        let detail = unsafe {
            let text = if self.session.is_null() { null_mut() } else { (self.f.last_error)(self.session) as *mut i8 };
            if text.is_null() { String::new() } else { std::ffi::CStr::from_ptr(text).to_string_lossy().into_owned() }
        };
        Err(format!("NVENC {what} failed ({status}) {detail}"))
    }

    unsafe fn configure(&mut self, v: &VideoSettings) -> Result<(), String> {
        let (f, s) = (self.f, self.session);
        let codec = if v.codec == Codec::Hevc { HEVC } else { H264 };
        let cap = |query| unsafe {
            let (mut p, mut value): (Caps, i32) = (zeroed(), 0);
            (p.version, p.query) = (version(1), query);
            (f.caps)(s, codec, &mut p, &mut value);
            value
        };
        let rate = v.rate();
        let lossless = rate == Rate::Lossless;
        if lossless && cap(CAP_LOSSLESS) == 0 {
            return Err("This graphics card cannot record lossless".into());
        }
        let hdr = v.color_space.hdr();
        if hdr && cap(CAP_TEN_BIT) == 0 {
            return Err("This graphics card cannot record HDR".into());
        }
        let preset = PRESETS[(v.preset.clamp(1, 7) - 1) as usize];
        let tuning = match v.tuning {
            _ if lossless => 4,
            Tuning::Quality => 1,
            Tuning::LowLatency => 2,
            Tuning::UltraLowLatency => 3,
        };
        unsafe {
            let mut p: Box<PresetConfig> = Box::new(zeroed());
            (p.version, p.config.version) = (version(4) | TOP, version(8) | TOP);
            self.check((f.preset_config)(s, codec, preset, tuning, &mut *p), "preset")?;
            let mut c = p.config;
            c.version = version(8) | TOP;

            let b = v.b_frames().min(cap(CAP_MAX_B_FRAMES).max(0) as u32);
            let mut gop = v.keyframe_interval();
            (c.gop, c.p_interval) = (gop, b as i32 + 1);
            c.profile = match (v.codec, v.profile) {
                (Codec::Hevc, _) if hdr => HEVC_MAIN10,
                (Codec::Hevc, _) => HEVC_MAIN,
                (_, Profile::High) => H264_HIGH,
                (_, Profile::Main) => H264_MAIN,
                (_, Profile::Baseline) => H264_BASELINE,
            };

            let r = &mut c.rate;
            let bps = v.bitrate_kbps().saturating_mul(1000);
            let peak = v.peak_kbps().saturating_mul(1000);
            (r.average, r.max, r.buffer, r.initial_delay) = (0, 0, 0, 0);
            match rate {
                Rate::Constant => (r.mode, r.average, r.max, r.buffer) = (RC_CONSTANT, bps, bps, bps),
                Rate::Variable => (r.mode, r.average, r.max, r.buffer) = (RC_VARIABLE, bps, peak, peak),
                Rate::Target => {
                    (r.mode, r.max, r.buffer) = (RC_VARIABLE, peak, peak);
                    r.target_quality = v.level.clamp(1, 51) as u8;
                }
                Rate::Fixed => (r.mode, r.qp) = (RC_CONSTANT_QP, [v.level.clamp(1, 51); 3]),
                Rate::Lossless => (r.mode, r.qp) = (RC_CONSTANT_QP, [0; 3]),
            }
            r.multi_pass = match v.multipass {
                _ if r.mode == RC_CONSTANT_QP => 0,
                Multipass::Off => 0,
                Multipass::Quarter => 1,
                Multipass::Full => 2,
            };
            let mut bit = |n: u32, on: bool| r.flags = r.flags & !(1 << n) | (on as u32) << n;
            let ahead = v.look_ahead && v.tuning == Tuning::Quality && !lossless && cap(CAP_LOOK_AHEAD) > 0;
            bit(3, v.adaptive && !lossless);
            bit(8, v.adaptive && !lossless && cap(CAP_TEMPORAL_AQ) > 0);
            bit(5, ahead);
            let extra = encoder_options(&v.extra).unwrap_or_default();
            let mut depth = LOOK_AHEAD;
            for (name, n) in extra {
                let mut bit = |b: u32, on: bool| r.flags = r.flags & !(1 << b) | (on as u32) << b;
                match name {
                    "min-qp" => (bit(0, true), r.other_qps[..3].fill(n)).0,
                    "max-qp" => (bit(1, true), r.other_qps[3..6].fill(n)).0,
                    "init-qp" => (bit(2, true), r.other_qps[6..].fill(n)).0,
                    "aq-strength" => r.flags = r.flags & !(15 << 12) | n << 12,
                    "vbv" => r.buffer = n * 1000,
                    "maxrate" => r.max = r.average.max(n * 1000),
                    "lookahead" => depth = n,
                    "gop" => gop = n,
                    "strict-gop" => bit(11, n == 1),
                    "nonref-p" => bit(10, n == 1),
                    "no-i-adapt" => bit(6, n == 1),
                    _ => bit(7, n == 1),
                }
            }
            c.gop = gop;
            r.look_ahead = if ahead { depth as u16 } else { 0 };

            let (primaries, transfer, matrix) = match v.color_space {
                ColorSpace::Rec709 => (1, 1, 1),
                ColorSpace::Rec601 => (6, 6, 6),
                ColorSpace::Pq => (9, 16, 9),
                ColorSpace::Hlg => (9, 18, 9),
            };
            let vui = |old: Vui| Vui {
                signal_present: 1,
                format: 5,
                full_range: v.full_range as u32,
                color_present: 1,
                primaries,
                transfer,
                matrix,
                ..old
            };
            // Uses the middle B-frame as a reference where the hardware can.
            let reference = if b >= 2 && cap(CAP_B_REFERENCE) & 2 != 0 { 2 } else { 0 };
            if v.codec == Codec::Hevc {
                let h = &mut c.codec.hevc;
                h.flags |= 1 << 7; // Headers with every keyframe.
                h.flags = h.flags & !(7 << 11) | (if hdr { 2 } else { 0 }) << 11; // Bits above eight.
                (h.idr_period, h.b_reference, h.vui) = (gop, reference, vui(h.vui));
            } else {
                let h = &mut c.codec.h264;
                h.flags |= 1 << 12;
                (h.idr_period, h.b_reference, h.vui) = (gop, reference, vui(h.vui));
                // Only High has the 8x8 transform, and Baseline has no CABAC.
                h.middle[5] = if v.profile == Profile::High { h.middle[5] } else { 1 };
                h.middle[8] = if v.profile == Profile::Baseline { 2 } else { h.middle[8] };
            }

            let mut i: Box<Initialize> = Box::new(zeroed());
            i.version = version(6) | TOP;
            (i.codec, i.preset, i.tuning) = (codec, preset, tuning);
            (i.size, i.aspect, i.max_size) = (self.size, self.size, self.size);
            i.fps = [v.fps.num, v.fps.den];
            i.decide_types = 1;
            i.config = &mut c;
            self.check((f.initialize)(s, &mut *i), "setup")?;
            i.config = null_mut();
            self.setup = Some((i, Box::new(c)));

            self.b_frames = b as usize;
            self.look_ahead = if ahead { depth as usize } else { 0 };
            for _ in 0..self.delay() + DEPTH + 1 {
                let mut o: CreateBitstream = zeroed();
                o.version = version(1);
                self.check((f.create_bitstream)(s, &mut o), "buffers")?;
                self.free.push(o.buffer);
            }
            Ok(())
        }
    }

    /// Changes the bitrate of a running stream, which has to have a constant one.
    pub fn set_bitrate(&mut self, kbps: u32) -> Result<(), String> {
        let Some((i, c)) = &mut self.setup else { return Ok(()) };
        let bps = kbps * 1000;
        (c.rate.average, c.rate.max, c.rate.buffer) = (bps, bps, bps);
        unsafe {
            let mut p: Box<Reconfigure> = Box::new(zeroed());
            p.version = version(1) | TOP;
            std::ptr::copy_nonoverlapping(&**i, &mut p.initialize, 1);
            p.initialize.config = &mut **c;
            self.check((self.f.reconfigure)(self.session, &mut *p), "bitrate")
        }
    }

    /// Whether another frame can go in before one has to come out.
    pub fn has_room(&self) -> bool {
        !self.free.is_empty()
    }

    /// Frames that will come out without putting more in.
    pub fn ready(&self) -> usize {
        self.ready
    }

    /// Hands in a frame. The caller makes sure there is room.
    pub fn submit(&mut self, target: Arc<Nv12Target>, pts: i64, duration: i64, key: bool) -> Result<(), String> {
        unsafe {
            let input = self.map(&target.texture)?;
            let output = self.free.pop().ok_or("The encoder has no free buffer")?;
            let mut p: Picture = zeroed();
            p.version = version(6) | TOP;
            (p.size, p.pitch, p.format, p.structure) = (self.size, self.size[0], self.format, 1);
            (p.input, p.output, p.time, p.duration, p.index) = (input, output, pts as u64, duration as u64, self.index);
            if key {
                p.flags = FORCE_IDR | OUTPUT_HEADERS;
            }
            self.index = self.index.wrapping_add(1);
            if self.times.is_empty() && self.pending.is_empty() {
                // Decode times run ahead of presentation times by the number of B-frames.
                self.times.extend((1..=self.b_frames as i64).rev().map(|i| pts - i * duration));
            }
            self.times.push_back(pts);
            self.pending.push_back(Pending { output, target });
            match (self.f.encode)(self.session, &mut p) {
                0 => self.ready = self.pending.len().saturating_sub(self.look_ahead),
                NEED_MORE_INPUT => {}
                e => self.check(e, "encode")?,
            }
            Ok(())
        }
    }

    unsafe fn map(&mut self, texture: &ID3D11Texture2D) -> Result<Ptr, String> {
        let key = texture.as_raw() as usize;
        unsafe {
            if !self.textures.contains_key(&key) {
                let mut r: Register = zeroed();
                r.version = version(4);
                (r.size, r.resource, r.format) = (self.size, texture.as_raw(), self.format);
                self.check((self.f.register)(self.session, &mut r), "register")?;
                let t = Texture { _texture: texture.clone(), registered: r.registered, mapped: null_mut(), uses: 0 };
                self.textures.insert(key, t);
            }
            // A still picture is sent many times over, sharing one mapping.
            if self.textures[&key].uses == 0 {
                let mut m: Map = zeroed();
                (m.version, m.registered) = (version(4), self.textures[&key].registered);
                self.check((self.f.map)(self.session, &mut m), "map")?;
                self.textures.get_mut(&key).unwrap().mapped = m.mapped;
            }
            let t = self.textures.get_mut(&key).unwrap();
            t.uses += 1;
            Ok(t.mapped)
        }
    }

    /// Waits for the oldest promised frame.
    pub fn receive(&mut self) -> Result<EncodedFrame, String> {
        let p = self.pending.pop_front().ok_or("Nothing to receive")?;
        self.ready -= 1;
        unsafe {
            let mut l: Lock = zeroed();
            (l.version, l.output) = (version(1) | TOP, p.output);
            let locked = (self.f.lock)(self.session, &mut l);
            self.check(locked, "read")?;
            let data = std::slice::from_raw_parts(l.data as *const u8, l.size as usize).to_vec();
            let unlocked = (self.f.unlock)(self.session, p.output);
            self.free.push(p.output);
            self.release(&p.target);
            self.check(unlocked, "unlock")?;
            let pts = l.time as i64;
            let dts = self.times.pop_front().unwrap_or(pts).min(pts);
            Ok(EncodedFrame { data: Arc::new(data), pts, dts, key: l.kind == PIC_IDR })
        }
    }

    unsafe fn release(&mut self, target: &Nv12Target) {
        if let Some(t) = self.textures.get_mut(&(target.texture.as_raw() as usize)) {
            t.uses -= 1;
            if t.uses == 0 {
                unsafe { (self.f.unmap)(self.session, t.mapped) };
            }
        }
    }

    /// Tells the encoder no more frames are coming, so everything held back becomes ready.
    pub fn finish(&mut self) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }
        unsafe {
            let mut p: Picture = zeroed();
            (p.version, p.flags) = (version(6) | TOP, END_OF_STREAM);
            self.check((self.f.encode)(self.session, &mut p), "finish")?;
        }
        self.ready = self.pending.len();
        Ok(())
    }
}

impl Drop for Nvenc {
    fn drop(&mut self) {
        if self.session.is_null() {
            return;
        }
        unsafe {
            for t in self.textures.values().filter(|t| t.uses > 0) {
                (self.f.unmap)(self.session, t.mapped);
            }
            for t in self.textures.values() {
                (self.f.unregister)(self.session, t.registered);
            }
            for o in self.free.drain(..).chain(self.pending.drain(..).map(|p| p.output)) {
                (self.f.destroy_bitstream)(self.session, o);
            }
            (self.f.destroy)(self.session);
        }
    }
}
