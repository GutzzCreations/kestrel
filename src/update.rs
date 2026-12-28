//! Looks for new versions on GitHub. Nothing about this PC is sent, and nothing is installed by
//! itself: the user gets a link.

use crate::model::Updates;
use windows::{
    Win32::Networking::WinHttp::*,
    core::{HSTRING, PCWSTR, w},
};

/// Where versions are published, as "owner/name". Set `KESTREL_UPDATES` while building. Without it
/// the app never connects anywhere for this.
pub const SOURCE: Option<&str> = option_env!("KESTREL_UPDATES");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub page: String,
}

/// The newest version on this channel, if it is newer than this one.
pub fn check(source: &str, channel: Updates) -> Result<Option<Update>, String> {
    let text = get("api.github.com", &format!("/repos/{source}/releases?per_page=20"))?;
    newest(&text, channel, VERSION)
}

fn newest(json: &str, channel: Updates, current: &str) -> Result<Option<Update>, String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|_| "The answer made no sense")?;
    let usable = list.iter().filter(|r| r["draft"] != true && (channel == Updates::Beta || r["prerelease"] != true));
    let found = usable.filter_map(|r| {
        let (tag, page) = (r["tag_name"].as_str()?, r["html_url"].as_str()?);
        // The link gets opened, so it has to lead where versions are published.
        page.starts_with("https://github.com/").then(|| (number(tag), tag, page))
    });
    let best = found.max_by_key(|f| f.0).filter(|f| f.0 > number(current));
    Ok(best.map(|(_, tag, page)| Update { version: tag.trim_start_matches('v').into(), page: page.into() }))
}

/// Orders versions. A finished one comes after its previews, such as 1.2.0-beta.3.
fn number(version: &str) -> ([u32; 3], bool, u32) {
    let v = version.trim_start_matches('v');
    let (main, preview) = v.split_once('-').map_or((v, None), |(a, b)| (a, Some(b)));
    let mut parts = main.split('.').map(|p| p.parse().unwrap_or(0));
    let main = [0; 3].map(|_: u32| parts.next().unwrap_or(0));
    let last = preview.and_then(|p| p.rsplit('.').next()?.parse().ok()).unwrap_or(0);
    (main, preview.is_none(), last)
}

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn get(host: &str, path: &str) -> Result<String, String> {
    const MOST: usize = 4 << 20;
    let handle = |p: *mut core::ffi::c_void| if p.is_null() { Err("No connection") } else { Ok(Handle(p)) };
    let lost = |_| "No connection to the update server".to_string();
    unsafe {
        let automatic = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = handle(WinHttpOpen(w!("Kestrel"), automatic, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000).map_err(lost)?;
        let server = handle(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(path);
        let none = PCWSTR::null();
        let request =
            handle(WinHttpOpenRequest(server.0, w!("GET"), &path, none, none, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(lost)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(lost)?;
        let (mut status, mut size) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        let to = Some(&mut status as *mut u32 as _);
        WinHttpQueryHeaders(request.0, what, none, to, &mut size, std::ptr::null_mut()).map_err(lost)?;
        if status != 200 {
            return Err(format!("The update server answered with {status}"));
        }
        let mut all = Vec::new();
        loop {
            let (mut part, mut n) = ([0u8; 16384], 0);
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut n).map_err(lost)?;
            if n == 0 || all.len() > MOST {
                return String::from_utf8(all).map_err(|_| "The answer made no sense".into());
            }
            all.extend_from_slice(&part[..n as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_newest_version_of_each_channel() {
        let one = |tag: &str, preview: bool, draft: bool| {
            format!(r#"{{"tag_name":"{tag}","html_url":"https://github.com/a/b/{tag}","prerelease":{preview},"draft":{draft}}}"#)
        };
        let json = format!("[{},{},{},{}]", one("v0.2.0", false, false), one("v0.10.0-beta.2", true, false), one("v0.9.1", false, false), one("v3.0.0", false, true));
        let find = |c, now| newest(&json, c, now).unwrap().map(|u| u.version);
        assert_eq!(find(Updates::Stable, "0.1.0").as_deref(), Some("0.9.1"));
        assert_eq!(find(Updates::Beta, "0.1.0").as_deref(), Some("0.10.0-beta.2"));
        assert_eq!(find(Updates::Beta, "0.10.0-beta.1").as_deref(), Some("0.10.0-beta.2"));
        assert_eq!(find(Updates::Beta, "0.10.0"), None);
        assert_eq!(find(Updates::Stable, "0.9.1"), None);
        let bad = json.replace("https://github.com/", "https://example.com/");
        assert_eq!(newest(&bad, Updates::Beta, "0.1.0").unwrap(), None);
        assert!(newest("<html>", Updates::Stable, "0.1.0").is_err());
    }

    /// Needs the internet.
    #[test]
    #[ignore]
    fn a_real_answer_is_understood() {
        assert!(check("obsproject/obs-studio", Updates::Stable).unwrap().is_some());
    }
}
