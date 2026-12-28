//! File names and folders for recordings.

use crate::model::{OutputSettings, ReplaySettings, VideoSettings};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::CoTaskMemFree, SystemInformation::GetLocalTime},
        UI::Shell::{FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::HSTRING,
};

/// The folder recordings go to when the user has not picked one.
pub fn default_folder() -> PathBuf {
    let videos = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        })
    };
    videos.map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Kestrel")
}

/// Makes text safe to use in a Windows file name.
pub fn sanitize(name: &str) -> String {
    clean(name, 60)
}

fn clean(name: &str, longest: usize) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.chars().take(longest).collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit());
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT") {
        return format!("{clean}_");
    }
    clean
}

/// Placeholders for file names, with what they become.
pub const TOKENS: &[(&str, &str)] = &[
    ("{game}", "Game being played, or Recording"),
    ("{scene}", "Scene name"),
    ("{date}", "Date, as 2027-01-31"),
    ("{time}", "Time, as 18-45-02"),
    ("{year}", "Year"),
    ("{month}", "Month"),
    ("{day}", "Day"),
    ("{hour}", "Hour"),
    ("{minute}", "Minute"),
    ("{second}", "Second"),
    ("{size}", "Picture size, as 1920x1080"),
    ("{fps}", "Frame rate"),
];

/// What the placeholders are filled in with.
pub struct Names<'a> {
    pub app: Option<&'a str>,
    pub scene: &'a str,
    pub video: &'a VideoSettings,
    pub kind: Kind<'a>,
}

#[derive(Clone, Copy)]
pub enum Kind<'a> {
    Recording,
    Replay(&'a ReplaySettings),
    Screenshot,
}

impl Kind<'_> {
    fn word(self) -> &'static str {
        match self {
            Self::Recording => "Recording",
            Self::Replay(_) => "Replay",
            Self::Screenshot => "Screenshot",
        }
    }
    fn extension(self) -> &'static str {
        if matches!(self, Self::Screenshot) { "png" } else { "mp4" }
    }
}

/// The file name for right now, without extension.
pub fn file_stem(o: &OutputSettings, n: &Names) -> String {
    let t = unsafe { GetLocalTime() };
    let two = |v: u16| format!("{v:02}");
    let app = n.app.map(sanitize).filter(|a| !a.is_empty());
    let mut s = o.pattern.clone();
    for (token, value) in [
        ("{game}", app.unwrap_or_else(|| if matches!(n.kind, Kind::Recording) { "Recording".into() } else { String::new() })),
        ("{scene}", sanitize(n.scene)),
        ("{date}", format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)),
        ("{time}", format!("{:02}-{:02}-{:02}", t.wHour, t.wMinute, t.wSecond)),
        ("{year}", t.wYear.to_string()),
        ("{month}", two(t.wMonth)),
        ("{day}", two(t.wDay)),
        ("{hour}", two(t.wHour)),
        ("{minute}", two(t.wMinute)),
        ("{second}", two(t.wSecond)),
        ("{size}", format!("{}x{}", n.video.width, n.video.height)),
        ("{fps}", n.video.fps.label()),
    ] {
        s = s.replace(token, &value);
    }
    match n.kind {
        Kind::Recording => {}
        Kind::Replay(r) => s = format!("{} {s} {}", r.prefix, r.suffix),
        Kind::Screenshot => s = format!("Screenshot {s}"),
    }
    let mut s = clean(&s, 150);
    if s.is_empty() {
        s = n.kind.word().into();
    }
    if o.no_spaces { s.replace(' ', "_") } else { s }
}

/// Picks a path and creates its folder. Unless the user wants files overwritten, or when `busy`
/// says the file is still being written, a number keeps the name unique.
pub fn new_path(o: &OutputSettings, n: &Names, busy: impl Fn(&Path) -> bool) -> std::io::Result<PathBuf> {
    let mut folder = o.folder.clone().unwrap_or_else(default_folder);
    if let Some(a) = n.app.map(sanitize).filter(|a| o.folder_per_game && !a.is_empty()) {
        folder.push(a);
    }
    std::fs::create_dir_all(&folder)?;
    let stem = file_stem(o, n);
    let extension = n.kind.extension();
    let plain = folder.join(format!("{stem}.{extension}"));
    Ok(if o.overwrite && !busy(&plain) { plain } else { unused(&folder, &stem, extension) })
}

fn unused(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.{extension}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|i| folder.join(format!("{stem} ({i}).{extension}"))).find(|p| !p.exists()).unwrap()
}

/// Free bytes on the drive that holds `path`, which does not have to exist yet.
pub fn free_space(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.exists())?;
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(existing.as_os_str()), Some(&mut free), None, None).ok()? };
    Some(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe() {
        assert_eq!(sanitize("Half-Life: Alyx / <beta>?"), "Half-Life Alyx beta");
        assert_eq!(sanitize("..  "), "");
        assert_eq!(sanitize("con"), "con_");
        assert_eq!(sanitize("com1.txt"), "com1.txt_");
        assert_eq!(sanitize("Command"), "Command");
        assert_eq!(sanitize("日本語 ゲーム"), "日本語 ゲーム");
        assert_eq!(sanitize(&"x".repeat(300)).len(), 60);
    }

    #[test]
    fn patterns_fill_in_and_tidy_up() {
        let (video, replay) = (VideoSettings::default(), ReplaySettings::default());
        let mut o = OutputSettings { pattern: "{game}/{size} {fps}fps {nope}".into(), ..Default::default() };
        let mut n = Names { app: None, scene: "Main", video: &video, kind: Kind::Recording };
        assert_eq!(file_stem(&o, &n), "Recording 1920x1080 60fps {nope}");
        o.no_spaces = true;
        n.kind = Kind::Replay(&replay);
        assert_eq!(file_stem(&o, &n), "Replay_1920x1080_60fps_{nope}");
        o.pattern = " ? ".into();
        n.kind = Kind::Recording;
        assert_eq!(file_stem(&o, &n), "Recording");
        o.pattern = "{date} {time}".into();
        assert_eq!(file_stem(&o, &n).len(), 19);
        assert!(TOKENS.iter().all(|t| file_stem(&OutputSettings { pattern: t.0.into(), ..Default::default() }, &n) != t.0));
    }

    #[test]
    fn paths_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("kestrel-names-{}", std::process::id()));
        let o = OutputSettings { folder: Some(dir.clone()), folder_per_game: true, ..Default::default() };
        let (video, replay) = (VideoSettings::default(), ReplaySettings::default());
        let n = Names { app: Some("My: Game"), scene: "Main", video: &video, kind: Kind::Replay(&replay) };
        let a = new_path(&o, &n, |_| false).unwrap();
        assert!(a.starts_with(dir.join("My Game")));
        assert!(a.file_name().unwrap().to_str().unwrap().starts_with("Replay My Game "));
        std::fs::write(dir.join("a.mp4"), "").unwrap();
        assert_eq!(unused(&dir, "a", "mp4"), dir.join("a (2).mp4"));
        let same = OutputSettings { folder: Some(dir.clone()), pattern: "a".into(), overwrite: true, ..Default::default() };
        let n = Names { kind: Kind::Recording, ..n };
        assert_eq!(new_path(&same, &n, |_| false).unwrap(), dir.join("a.mp4"));
        assert_eq!(new_path(&same, &n, |_| true).unwrap(), dir.join("a (2).mp4"));
        assert!(free_space(&dir.join("missing").join("x.mp4")).unwrap() > 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
