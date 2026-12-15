//! `%USERPROFILE%\.config\aea\.sweep\config.json`: a few settings, all optional.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FILE: &str = "config.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The folder or drive scanned last; scanned again on start.
    pub last_root: Option<PathBuf>,
    /// How many of the largest files to keep.
    pub top_files: usize,
    /// Files smaller than this are not checked for duplicates.
    pub duplicate_min_kb: u64,
    /// Installers in Downloads older than this are suggested for cleanup.
    pub installer_age_days: u64,
    /// Folders left out of every scan.
    pub exclude: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            last_root: None,
            top_files: 200,
            duplicate_min_kb: 1024,
            installer_age_days: 30,
            exclude: Vec::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".config").join("aea").join(".sweep")
}

/// A missing file gives the defaults; a broken one gives the defaults and the error,
/// and the caller must not save over it.
pub fn load(dir: &Path) -> (Config, Option<String>) {
    match fs::read_to_string(dir.join(FILE)) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(format!("{FILE}: {e}"))),
        },
        Err(_) => (Config::default(), None),
    }
}

pub fn save(dir: &Path, c: &Config) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("config.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(c)?)?;
    fs::rename(tmp, dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_partial_and_broken() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(load(t.path()), (Config::default(), None));

        fs::write(t.path().join(FILE), r#"{"top_files": 50}"#).unwrap();
        let (c, err) = load(t.path());
        assert!(err.is_none());
        assert_eq!(c.top_files, 50);
        assert_eq!(c.duplicate_min_kb, 1024);

        fs::write(t.path().join(FILE), "{oops").unwrap();
        let (c, err) = load(t.path());
        assert_eq!(c, Config::default());
        assert!(err.is_some());

        let c = Config {
            last_root: Some("D:\\".into()),
            ..Config::default()
        };
        save(t.path(), &c).unwrap();
        assert_eq!(load(t.path()).0, c);
    }
}
