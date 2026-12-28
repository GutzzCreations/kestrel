//! Loading and saving JSON files without ever losing the user's data.

use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

/// `%APPDATA%\Kestrel`, or `KESTREL_DATA` when set (used by tests and portable installs).
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KESTREL_DATA") {
        return dir.into();
    }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("Kestrel")
}

/// Reads a file. A missing file gives defaults. A damaged one is kept beside it as `.bad`
/// and also gives defaults; the second value tells the caller to mention it.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> (T, bool) {
    let Ok(bytes) = fs::read(path) else { return (T::default(), false) };
    match serde_json::from_slice(&bytes) {
        Ok(v) => (v, false),
        Err(_) => {
            let _ = fs::copy(path, path.with_extension("bad"));
            (T::default(), true)
        }
    }
}

/// Writes to a temporary file, flushes it, then swaps it in, so a crash leaves the old copy.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(value).map_err(io::Error::other)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, Settings};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kestrel-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trip_and_missing() {
        let d = dir("store");
        let p = d.join("project.json");
        assert_eq!(load::<Project>(&p), (Project::default(), false));
        let mut project = Project::default();
        project.add_scene("Second");
        save(&p, &project).unwrap();
        assert_eq!(load::<Project>(&p), (project, false));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn damaged_file_is_preserved() {
        let d = dir("bad");
        let p = d.join("settings.json");
        fs::write(&p, "{\"video\": {\"wid").unwrap();
        assert_eq!(load::<Settings>(&p), (Settings::default(), true));
        assert_eq!(fs::read_to_string(p.with_extension("bad")).unwrap(), "{\"video\": {\"wid");
        fs::remove_dir_all(d).unwrap();
    }
}
