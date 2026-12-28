//! Mixes the channels into tracks and encodes them. Runs only while something is being recorded
//! or buffered.

use super::{
    aac::{Encoder, FRAME},
    device::Controls,
    duration,
    resample::Resampler,
    ring::{Ring, Stereo},
    to_samples, to_ticks,
};
use crate::model::TrackPlan;
use parking_lot::Mutex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

/// How far behind real time the mixer reads, so every device has delivered its samples.
const LATENCY: i64 = 6_000;

#[derive(Clone)]
pub struct Input {
    pub ring: Arc<Mutex<Ring>>,
    pub controls: Arc<Controls>,
    /// Place in the mixer, which is also its bit in `TrackPlan::channels`.
    pub channel: usize,
}

/// One track on its way into the file.
struct Track {
    encoder: Encoder,
    /// Only when the file is not at 48 kHz.
    resampler: Option<Resampler>,
    waiting: Vec<Stereo>,
    frames: i64,
}

pub struct Mixer {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Mixer {
    /// Calls `sink(track, aac, pts)` for every encoded frame from `start` on.
    pub fn start(
        inputs: Vec<Input>,
        plan: Vec<TrackPlan>,
        mono: bool,
        rate: u32,
        start: i64,
        clock: fn() -> i64,
        sink: impl Fn(usize, &[u8], i64) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = std::thread::Builder::new()
            .name("audio mixer".into())
            .spawn(move || {
                let tracks = plan.len();
                let made = plan.iter().map(|t| {
                    let resampler = (rate as i64 != super::RATE).then(Resampler::default);
                    Encoder::new(t.kbps, rate).map(|encoder| Track { encoder, resampler, waiting: Vec::new(), frames: 0 })
                });
                let Ok(mut made) = made.collect::<Result<Vec<_>, _>>() else {
                    return;
                };
                let start = to_ticks(to_samples(start));
                let mut gains = vec![0.0f32; inputs.len()];
                let mut pos = to_samples(start + 1);
                let mut raw = vec![[0.0f32; 2]; FRAME];
                let mut mix = vec![vec![[0.0f32; 2]; FRAME]; tracks];
                while !s.load(Relaxed) {
                    while pos + FRAME as i64 + LATENCY <= to_samples(clock()) {
                        mix.iter_mut().for_each(|m| m.fill([0.0; 2]));
                        for (i, input) in inputs.iter().enumerate() {
                            input.ring.lock().read(pos, &mut raw);
                            gains[i] = apply_gain(&mut raw, gains[i], input.controls.gain());
                            if mono {
                                raw.iter_mut().for_each(|s| *s = [(s[0] + s[1]) * 0.5; 2]);
                            }
                            for (track, plan) in mix.iter_mut().zip(&plan) {
                                if plan.channels >> input.channel & 1 == 1 {
                                    add(track, &raw);
                                }
                            }
                        }
                        for (i, (t, mix)) in made.iter_mut().zip(&mix).enumerate() {
                            match &mut t.resampler {
                                Some(r) => r.run(mix, &mut t.waiting),
                                None => t.waiting.extend_from_slice(mix),
                            }
                            while let Some(block) = t.waiting.first_chunk::<FRAME>() {
                                let _ = t.encoder.encode(&block.map(|s| s.map(limit)), |aac| {
                                    sink(i, aac, start + duration(t.frames * FRAME as i64, rate));
                                    t.frames += 1;
                                });
                                t.waiting.drain(..FRAME);
                            }
                        }
                        pos += FRAME as i64;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            })
            .expect("spawn mixer thread");
        Self { stop, thread: Some(thread) }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Ramps from the previous gain over the block, so fader moves and mutes do not click.
pub(super) fn apply_gain(samples: &mut [Stereo], from: f32, to: f32) -> f32 {
    let step = (to - from) / samples.len() as f32;
    let mut g = from;
    for s in samples {
        g += step;
        s[0] *= g;
        s[1] *= g;
    }
    to
}

fn add(into: &mut [Stereo], from: &[Stereo]) {
    for (a, b) in into.iter_mut().zip(from) {
        a[0] += b[0];
        a[1] += b[1];
    }
}

/// Transparent up to about -2 dB, then bends smoothly instead of clipping.
fn limit(v: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let a = v.abs();
    let a = if a <= KNEE { a } else { KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh() };
    a.copysign(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_ramps_and_reaches_its_target() {
        let mut s = vec![[1.0; 2]; 100];
        assert_eq!(apply_gain(&mut s, 1.0, 0.0), 0.0);
        assert!(s[0][0] > 0.98 && s[99][0].abs() < 1e-3);
        assert!(s.windows(2).all(|w| w[1][0] <= w[0][0]));
    }

    #[test]
    fn limiter_is_transparent_then_soft() {
        assert_eq!((limit(0.5), limit(-0.5)), (0.5, -0.5));
        assert!((0.97..=1.0).contains(&limit(3.0)) && (-1.0..=-0.97).contains(&limit(-3.0)));
        assert!(limit(1.0) < limit(1.2));
    }

    #[test]
    fn channels_land_in_their_tracks() {
        use crate::{engine::clock, model::AudioChannel};
        let input = |channel, level: f32| {
            let mut ring = Ring::default();
            ring.write(to_samples(clock::now()) - 20_000, &vec![[level, 0.0]; 40_000]);
            let controls = Arc::new(Controls::new(&AudioChannel::default()));
            Input { ring: Arc::new(Mutex::new(ring)), controls, channel }
        };
        let plan = |channels| TrackPlan { name: String::new(), kbps: 320, channels };
        let seen = Arc::new(Mutex::new([0usize; 2]));
        let s = seen.clone();
        let inputs = vec![input(0, 0.5), input(3, 0.25)];
        let start = clock::now();
        let mixer = Mixer::start(inputs, vec![plan(0b1001), plan(0b1000)], true, 44_100, start, clock::now, move |t, d, _| {
            s.lock()[t] += d.len();
        });
        std::thread::sleep(Duration::from_millis(400));
        drop(mixer);
        assert!(seen.lock().iter().all(|n| *n > 100), "{:?}", seen.lock());
    }
}
