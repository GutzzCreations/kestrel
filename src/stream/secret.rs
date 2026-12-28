//! Keeps stream keys unreadable to other people. Windows ties them to this user account.

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    },
    core::w,
};

/// Encrypted and written as hexadecimal digits. Nothing stays nothing.
pub fn hide(secret: &str) -> String {
    if secret.is_empty() {
        return String::new();
    }
    let out = unsafe {
        run(secret.as_bytes(), |i, o| CryptProtectData(i, w!("Kestrel"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o))
    };
    out.unwrap_or_default().iter().map(|b| format!("{b:02x}")).collect()
}

/// Empty when it was hidden by someone else or on another PC.
pub fn reveal(hidden: &str) -> String {
    let bytes: Option<Vec<u8>> =
        (0..hidden.len() / 2).map(|i| u8::from_str_radix(hidden.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    let Some(bytes) = bytes.filter(|b| !b.is_empty()) else { return String::new() };
    let out = unsafe { run(&bytes, |i, o| CryptUnprotectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o)) };
    out.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
}

unsafe fn run(
    data: &[u8],
    f: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>,
) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    f(&input, &mut out).ok()?;
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_back_and_junk_does_not() {
        let hidden = hide("made-up key \u{fc}");
        assert!(hidden.len() > 40 && !hidden.contains("made"));
        assert_eq!(reveal(&hidden), "made-up key \u{fc}");
        for junk in ["", "zz", "00ff", "\u{fc}\u{fc}", &hidden[2..]] {
            assert_eq!(reveal(junk), "");
        }
    }
}
