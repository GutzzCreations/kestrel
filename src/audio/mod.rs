pub mod aac;
mod aac_high;
mod aac_tables;
pub mod device;
pub mod mixer;
pub mod monitor;
mod resample;
pub mod ring;

/// Everything is captured and mixed at this rate.
pub const RATE: i64 = 48_000;

/// Converts a time in 100 ns units to a sample index at 48 kHz.
pub fn to_samples(ticks: i64) -> i64 {
    (ticks as i128 * RATE as i128 / 10_000_000) as i64
}

/// Converts a sample index at 48 kHz to 100 ns units.
pub fn to_ticks(samples: i64) -> i64 {
    (samples as i128 * 10_000_000 / RATE as i128) as i64
}

/// How long `n` samples at some other rate last, in 100 ns units.
pub fn duration(n: i64, rate: u32) -> i64 {
    (n as i128 * 10_000_000 / rate as i128) as i64
}
