//! What Kestrel itself costs, for the statistics display.

use std::time::Instant;
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

pub struct Meter {
    busy: f64,
    at: Instant,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Usage {
    /// Percent of the whole processor, as Task Manager shows it.
    pub cpu: f32,
    /// Private memory in use, in bytes.
    pub memory: u64,
}

/// Processor time used so far, in seconds.
fn busy() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut t;
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) };
    let seconds = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    if ok.is_ok() { seconds(t[2]) + seconds(t[3]) } else { 0.0 }
}

impl Default for Meter {
    fn default() -> Self {
        Self { busy: busy(), at: Instant::now() }
    }
}

impl Meter {
    /// The average since the last call.
    pub fn read(&mut self) -> Usage {
        let (now, at) = (busy(), Instant::now());
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let elapsed = (at - self.at).as_secs_f64().max(1e-3);
        let cpu = ((now - self.busy) / elapsed / cores * 100.0).clamp(0.0, 100.0) as f32;
        (self.busy, self.at) = (now, at);
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&m) as u32;
        m.cb = size;
        let p = &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS;
        let known = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), p, size) }.is_ok();
        Usage { cpu, memory: if known { m.PrivateWorkingSetSize as u64 } else { 0 } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_work_and_memory() {
        let mut m = Meter::default();
        let start = Instant::now();
        while start.elapsed().as_millis() < 200 {
            std::hint::black_box(0);
        }
        let u = m.read();
        assert!(u.cpu > 1.0 && u.cpu <= 100.0, "{u:?}");
        assert!(u.memory > 1 << 20 && u.memory < 8 << 30, "{u:?}");
    }
}
