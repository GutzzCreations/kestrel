//! Small things Kestrel asks of Windows itself.

use windows::Win32::{
    Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
    System::Registry::{HKEY, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
};
use windows::core::{HSTRING, PCWSTR, w};

/// Whether Windows shows apps in light colors.
pub fn windows_is_light() -> bool {
    let mut light = 0u32;
    let mut size = 4u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut u32 as _),
            Some(&mut size),
        )
    };
    found.is_ok() && light != 0
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Makes Windows start Kestrel when the user signs in, or stops it from doing so.
pub fn start_with_windows(on: bool, minimized: bool) -> windows::core::Result<()> {
    set_run_entry(HKEY_CURRENT_USER, RUN, w!("Kestrel"), on.then(|| run_command(&std::env::current_exe().unwrap_or_default(), minimized)))
}

fn run_command(exe: &std::path::Path, minimized: bool) -> String {
    format!("\"{}\"{}", exe.display(), if minimized { " --minimized" } else { "" })
}

fn set_run_entry(root: HKEY, key: PCWSTR, name: PCWSTR, command: Option<String>) -> windows::core::Result<()> {
    unsafe {
        let old = read_text(root, key, name);
        match command {
            Some(c) if old.as_deref() == Some(&c) => {}
            Some(c) => {
                let text = HSTRING::from(c);
                RegSetKeyValueW(root, key, name, REG_SZ.0, Some(text.as_ptr() as _), (text.len() as u32 + 1) * 2).ok()?;
            }
            None if old.is_none() => {}
            None => RegDeleteKeyValueW(root, key, name).ok()?,
        }
    }
    Ok(())
}

fn read_text(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = 2048u32;
    unsafe { RegGetValueW(root, key, name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as _), Some(&mut size)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

/// The short sounds Kestrel makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Start,
    Stop,
    Saved,
}

/// Plays a tone without waiting for it.
pub fn play(tone: Tone) {
    use std::sync::OnceLock;
    // Windows reads the sound while it plays, so it has to stay where it is.
    static SOUNDS: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
    let wave = SOUNDS[tone as usize].get_or_init(|| wave(tone));
    unsafe {
        let _ = PlaySoundW(PCWSTR(wave.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Two soft notes as a WAV file: rising, falling, or the same twice.
fn wave(tone: Tone) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let notes: [f32; 2] = match tone {
        Tone::Start => [587.3, 880.0],
        Tone::Stop => [880.0, 587.3],
        Tone::Saved => [987.8, 987.8],
    };
    let (gap, length) = (0.09f32, 0.32f32);
    let count = (length * RATE as f32) as usize;
    let samples = (0..count).map(|i| {
        let t = i as f32 / RATE as f32;
        let note = |start: f32, f: f32| {
            let t = t - start;
            if t < 0.0 { 0.0 } else { (t * f * std::f32::consts::TAU).sin() * (t / 0.006).min(1.0) * (-t * 18.0).exp() }
        };
        // Ends in silence, or it would click.
        let end = ((length - t) / 0.03).clamp(0.0, 1.0);
        ((note(0.0, notes[0]) + note(gap, notes[1])) * end * 0.22 * i16::MAX as f32) as i16
    });
    let size = count as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([RATE, RATE * 2].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.flat_map(i16::to_le_bytes));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_whole_wave_files_that_end_quietly() {
        for tone in [Tone::Start, Tone::Stop, Tone::Saved] {
            let w = wave(tone);
            assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
            assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
            let last = i16::from_le_bytes(w[w.len() - 2..].try_into().unwrap());
            assert!(last.abs() < 50, "{tone:?} ends at {last}");
        }
    }

    #[test]
    fn writes_and_removes_a_start_entry() {
        // A key of its own, so the real list of startup apps stays as it is.
        let key = w!("Software\\Kestrel test");
        let name = w!("Kestrel");
        let command = run_command(std::path::Path::new("C:\\Some Folder\\kestrel.exe"), true);
        assert_eq!(command, "\"C:\\Some Folder\\kestrel.exe\" --minimized");
        set_run_entry(HKEY_CURRENT_USER, key, name, Some(command.clone())).unwrap();
        assert_eq!(read_text(HKEY_CURRENT_USER, key, name), Some(command));
        set_run_entry(HKEY_CURRENT_USER, key, name, None).unwrap();
        assert_eq!(read_text(HKEY_CURRENT_USER, key, name), None);
        set_run_entry(HKEY_CURRENT_USER, key, name, None).unwrap();
        unsafe {
            let _ = windows::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, key);
        }
    }
}
