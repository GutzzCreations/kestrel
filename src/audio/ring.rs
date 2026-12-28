//! A ring of stereo samples addressed by absolute time.
//!
//! Audio devices run on their own clocks and go quiet without notice. Writing by timestamp means
//! gaps come out as silence, and slow drift is absorbed by stretching a packet by one sample
//! at a time instead of by audible jumps.

pub type Stereo = [f32; 2];

const CAPACITY: usize = 48_000;
/// Beyond this the timestamps really jumped, so follow them.
const RESYNC: i64 = 2_400;
/// Smoothed error that triggers a one-sample correction.
const SLEW: f32 = 48.0;

pub struct Ring {
    buf: Vec<Stereo>,
    /// Index after the newest sample.
    cursor: Option<i64>,
    /// Index of the oldest sample written since the last jump back.
    first: i64,
    drift: f32,
    scratch: Vec<Stereo>,
}

impl Default for Ring {
    fn default() -> Self {
        Self { buf: vec![[0.0; 2]; CAPACITY], cursor: None, first: 0, drift: 0.0, scratch: Vec::new() }
    }
}

impl Ring {
    /// Stores samples whose first one was captured at sample index `pos`.
    pub fn write(&mut self, pos: i64, samples: &[Stereo]) {
        let expected = *self.cursor.get_or_insert_with(|| {
            self.first = pos;
            pos
        });
        let error = pos - expected;
        if error.abs() > RESYNC {
            if error > 0 {
                for i in (expected..pos).rev().take(CAPACITY) {
                    self.put(i, [0.0; 2]);
                }
            } else {
                self.first = pos;
            }
            self.cursor = Some(pos);
            self.drift = 0.0;
            return self.append(samples);
        }
        self.drift += (error as f32 - self.drift) * 0.05;
        if self.drift.abs() > SLEW && samples.len() > 8 {
            // Device behind the clock: stretch. Ahead: squeeze.
            let step = self.drift.signum();
            self.drift -= step;
            let n = (samples.len() as i64 + step as i64) as usize;
            let mut out = std::mem::take(&mut self.scratch);
            out.clear();
            let ratio = (samples.len() - 1) as f32 / (n - 1) as f32;
            out.extend((0..n).map(|i| {
                let x = i as f32 * ratio;
                let a = (x as usize).min(samples.len() - 1);
                let b = (a + 1).min(samples.len() - 1);
                let f = x - a as f32;
                [0, 1].map(|c| samples[a][c] + (samples[b][c] - samples[a][c]) * f)
            }));
            self.append(&out);
            self.scratch = out;
        } else {
            self.append(samples);
        }
    }

    fn append(&mut self, samples: &[Stereo]) {
        let start = self.cursor.unwrap();
        for (i, s) in samples.iter().enumerate() {
            self.put(start + i as i64, *s);
        }
        self.cursor = Some(start + samples.len() as i64);
    }

    fn put(&mut self, index: i64, s: Stereo) {
        self.buf[index.rem_euclid(CAPACITY as i64) as usize] = s;
    }

    /// Fills `out` with the samples starting at `pos`. Anything not captured is silence.
    pub fn read(&self, pos: i64, out: &mut [Stereo]) {
        let end = self.cursor.unwrap_or(i64::MIN);
        let start = self.first.max(end.saturating_sub(CAPACITY as i64));
        for (i, o) in out.iter_mut().enumerate() {
            let at = pos + i as i64;
            *o = if at >= start && at < end { self.buf[at.rem_euclid(CAPACITY as i64) as usize] } else { [0.0; 2] };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_and_the_unknown_are_silent() {
        let mut r = Ring::default();
        let mut out = [[9.0; 2]; 4];
        r.read(0, &mut out);
        assert_eq!(out, [[0.0; 2]; 4]);
        r.write(1000, &[[1.0; 2]; 480]);
        r.write(20_000, &[[2.0; 2]; 480]);
        r.read(998, &mut out);
        assert_eq!(out, [[0.0; 2], [0.0; 2], [1.0; 2], [1.0; 2]]);
        r.read(1479, &mut out);
        assert_eq!(out, [[1.0; 2], [0.0; 2], [0.0; 2], [0.0; 2]]);
        r.read(20_478, &mut out);
        assert_eq!(out, [[2.0; 2], [2.0; 2], [0.0; 2], [0.0; 2]]);
    }

    #[test]
    fn jitter_is_ignored_but_drift_is_followed_smoothly() {
        // A device running 0.05 % slow, with +-0.5 ms of timestamp jitter, for ten minutes.
        let mut r = Ring::default();
        let (mut true_pos, mut phase) = (0.0f64, 0.0f32);
        let mut worst = 0.0f32;
        let mut last = 0.0;
        for i in 0..60_000i64 {
            let jitter = if i % 2 == 0 { 24 } else { -24 };
            let packet: Vec<Stereo> = (0..480)
                .map(|_| {
                    phase = (phase + 0.02) % std::f32::consts::TAU;
                    [phase.sin(); 2]
                })
                .collect();
            let before = r.cursor.unwrap_or(0);
            r.write(true_pos as i64 + jitter, &packet);
            let mut out = vec![[0.0; 2]; (r.cursor.unwrap() - before) as usize];
            r.read(before, &mut out);
            for s in out {
                worst = worst.max((s[0] - last as f32).abs());
                last = s[0];
            }
            true_pos += 480.0 * 1.0005;
        }
        let error = r.cursor.unwrap() as f64 - true_pos;
        assert!(error.abs() < 120.0, "ended {error} samples off");
        assert!(worst < 0.05, "jump of {worst}");
    }

    #[test]
    fn clock_jumping_back_does_not_replay_old_audio() {
        let mut r = Ring::default();
        r.write(40_000, &[[1.0; 2]; 480]);
        r.write(10_000, &[[2.0; 2]; 480]);
        let mut out = [[9.0; 2]; 2];
        r.read(10_479, &mut out);
        assert_eq!(out, [[2.0; 2], [0.0; 2]]);
        r.read(9_998, &mut out);
        assert_eq!(out, [[0.0; 2]; 2]);
    }
}
