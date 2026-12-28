//! Turns 48 kHz sound into 44.1 kHz.

use super::ring::Stereo;

/// 44.1 kHz is 147/160 of 48 kHz, so 147 filters cover every position between two samples.
const UP: usize = 147;
const DOWN: usize = 160;
const TAPS: usize = 64;

pub struct Resampler {
    filters: Vec<[f32; TAPS]>,
    /// The end of the previous input, then the new one.
    held: Vec<Stereo>,
    /// Where the next output falls: a sample in `held`, and how many 147ths past it.
    at: usize,
    phase: usize,
}

impl Default for Resampler {
    fn default() -> Self {
        // A sinc that stops at 22.05 kHz, faded out by a Kaiser window: flat to 20 kHz, and what
        // would fold back below that is 80 dB down.
        let bessel = |x: f64| (1..30).fold((1.0, 1.0), |(sum, t), k| {
            let t: f64 = t * (x / 2.0 / k as f64).powi(2);
            (sum + t, t)
        }).0;
        let cut = 44.1 / 48.0;
        let filters = (0..UP).map(|p| {
            let mut f: [f64; TAPS] = std::array::from_fn(|i| {
                let x = i as f64 - (TAPS / 2 - 1) as f64 - p as f64 / UP as f64;
                let w = (1.0 - (x / (TAPS / 2) as f64).powi(2)).max(0.0).sqrt();
                let a = std::f64::consts::PI * x * cut;
                (if a.abs() < 1e-9 { 1.0 } else { a.sin() / a }) * bessel(8.0 * w)
            });
            let sum: f64 = f.iter().sum();
            f.iter_mut().for_each(|v| *v /= sum);
            f.map(|v| v as f32)
        });
        // Silence before the start lets the first output line up with the first input.
        Self { filters: filters.collect(), held: vec![[0.0; 2]; TAPS / 2 - 1], at: 0, phase: 0 }
    }
}

impl Resampler {
    /// Adds what comes out for `input` to `out`. The end of it waits for the next call.
    pub fn run(&mut self, input: &[Stereo], out: &mut Vec<Stereo>) {
        self.held.extend_from_slice(input);
        while self.at + TAPS <= self.held.len() {
            let mut v = [0.0; 2];
            for (s, k) in self.held[self.at..self.at + TAPS].iter().zip(&self.filters[self.phase]) {
                v[0] += s[0] * k;
                v[1] += s[1] * k;
            }
            out.push(v);
            self.phase += DOWN;
            self.at += self.phase / UP;
            self.phase %= UP;
        }
        self.held.drain(..self.at);
        self.at = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_keep_their_pitch_and_place() {
        let tone = |hz: f64, rate: f64, i: usize| (i as f64 * hz / rate * std::f64::consts::TAU).sin() as f32;
        for (hz, most) in [(50.0, 2e-4), (1000.0, 2e-4), (15_000.0, 2e-4), (19_000.0, 2e-3)] {
            let input: Vec<Stereo> = (0..48_000).map(|i| [tone(hz, 48_000.0, i), 0.25]).collect();
            let (mut r, mut out) = (Resampler::default(), Vec::new());
            input.chunks(1024).for_each(|c| r.run(c, &mut out));
            assert!((44_100 - 32..=44_100).contains(&out.len()), "{}", out.len());
            for (i, s) in out.iter().enumerate().skip(100) {
                assert!((s[0] - tone(hz, 44_100.0, i)).abs() < most, "{hz} Hz at {i}: {}", s[0]);
                assert!((s[1] - 0.25).abs() < 1e-5);
            }
        }
        // 23.5 kHz does not exist at 44.1 kHz, and must not come back as another tone.
        let input: Vec<Stereo> = (0..48_000).map(|i| [tone(23_900.0, 48_000.0, i); 2]).collect();
        let (mut r, mut out) = (Resampler::default(), Vec::new());
        r.run(&input, &mut out);
        let loudest = out[100..].iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(loudest < 0.02, "{loudest}");
    }
}
