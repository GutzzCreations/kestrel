//! Time and precise waiting.

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        Threading::*,
    },
};

/// Now, in 100 ns units. The same clock Windows stamps audio packets with.
pub fn now() -> i64 {
    let (mut count, mut freq) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut freq);
    }
    (count as i128 * 10_000_000 / freq.max(1) as i128) as i64
}

/// Sleeps with sub-millisecond accuracy, without raising the system timer rate or spinning.
pub struct Sleeper(HANDLE);

impl Sleeper {
    pub fn new() -> Self {
        let timer = unsafe {
            CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
        };
        Self(timer.unwrap_or_default())
    }

    pub fn until(&self, due: i64) {
        let wait = due - now();
        if wait <= 0 {
            return;
        }
        unsafe {
            if !self.0.is_invalid() && SetWaitableTimer(self.0, &-wait, 0, None, None, false).is_ok() {
                WaitForSingleObject(self.0, INFINITE);
            } else {
                std::thread::sleep(std::time::Duration::from_nanos(wait as u64 * 100));
            }
        }
    }
}

impl Default for Sleeper {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeps_accurately() {
        let s = Sleeper::new();
        let mut late: Vec<i64> = (0..30)
            .map(|_| {
                let due = now() + 50_000;
                s.until(due);
                now() - due
            })
            .collect();
        late.sort();
        assert!(late[0] >= 0);
        assert!(late[15] < 20_000, "typically {} us late", late[15] / 10);
    }
}
