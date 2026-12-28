//! Where encoded packets go: a file on disk, a buffer in memory, or both.

pub mod naming;
pub mod recorder;
pub mod replay;
pub mod screenshot;

use crate::{encode::video::EncodedFrame, mux::mp4::AudioTrack, stream::Streamer};
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone)]
pub enum Packet {
    Video { data: Arc<Vec<u8>>, pts: i64, dts: i64, key: bool },
    Audio { track: usize, data: Arc<[u8]>, pts: i64 },
}

impl Packet {
    pub fn pts(&self) -> i64 {
        match self {
            Self::Video { pts, .. } | Self::Audio { pts, .. } => *pts,
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Self::Video { data, .. } => data.len(),
            Self::Audio { data, .. } => data.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Everything about the stream that a file header needs, apart from the parameter sets.
#[derive(Clone, Debug)]
pub struct StreamInfo {
    pub video: crate::model::VideoSettings,
    pub audio: Vec<AudioTrack>,
}

/// Hands each packet to whoever is listening.
#[derive(Default)]
pub struct Hub {
    /// The newest is the current one. Others are finishing a file that was split off.
    pub recorders: Mutex<Vec<recorder::Recorder>>,
    pub replay: Mutex<Option<replay::ReplayBuffer>>,
    pub stream: Mutex<Option<Arc<Streamer>>>,
}

impl Hub {
    pub fn video(&self, f: EncodedFrame) {
        self.send(Packet::Video { data: f.data, pts: f.pts, dts: f.dts, key: f.key });
    }

    pub fn audio(&self, track: usize, data: &[u8], pts: i64) {
        self.send(Packet::Audio { track, data: data.into(), pts });
    }

    fn send(&self, p: Packet) {
        for r in &*self.recorders.lock() {
            r.send(p.clone());
        }
        if let Some(s) = &*self.stream.lock() {
            s.push(p.clone());
        }
        if let Some(r) = &mut *self.replay.lock() {
            r.push(p);
        }
    }
}
