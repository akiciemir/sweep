//! Cleanup suggestions: places that only hold leftovers, and build output found by a scan.
//! Nothing here removes anything; the UI sends the chosen items to the Recycle Bin.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::protect::Guard;
use crate::scan::Tree;

const REPARSE_POINT: u32 = 0x400;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Temp,
    CrashDumps,
    Installers,
    Build,
    RecycleBin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub kind: Kind,
    pub title: &'static str,
    pub why: String,
    pub size: u64,
    /// Empty for the Recycle Bin, which is emptied as a whole.
    pub items: Vec<Item>,
}

pub struct Places {
    pub temp: PathBuf,
    pub crash_dumps: PathBuf,
    pub downloads: PathBuf,
}

impl Places {
    pub fn from_env() -> Self {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from).unwrap_or_default();
        Self {
            temp: std::env::temp_dir(),
            crash_dumps: var("LOCALAPPDATA").join("CrashDumps"),
            downloads: var("USERPROFILE").join("Downloads"),
        }
    }
}

/// Bytes in a file or folder and the newest change time anywhere inside it,
/// links not followed, unreadable parts skipped.
pub fn measure(path: &Path) -> (u64, Option<SystemTime>) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, None);
    };
    let mut newest = meta.modified().ok();
    if !meta.is_dir() {
        return (meta.len(), newest);
    }
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.file_attributes() & REPARSE_POINT != 0 {
                continue;
            }
            newest = newest.max(m.modified().ok());
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    (total, newest)
}

fn entries(dir: &Path) -> impl Iterator<Item = (PathBuf, std::fs::Metadata)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.path(), e.metadata().ok()?)))
}

fn older_than(meta: &std::fs::Metadata, now: SystemTime, age: Duration) -> bool {
    meta.modified()
        .ok()
        .and_then(|m| now.duration_since(m).ok())
        .is_some_and(|d| d >= age)
}

fn suggestion(
    kind: Kind,
    title: &'static str,
    why: String,
    items: Vec<Item>,
) -> Option<Suggestion> {
    let size = items.iter().map(|i| i.size).sum();
    (!items.is_empty()).then_some(Suggestion {
        kind,
        title,
        why,
        size,
        items,
    })
}

/// Temp files, crash dumps and old installers in Downloads.
pub fn known(
    places: &Places,
    installer_age_days: u64,
    now: SystemTime,
    guard: &Guard,
) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let keep = |p: &Path| !guard.is_protected(p);

    // A folder counts as old only when nothing inside it changed lately.
    let temp: Vec<Item> = entries(&places.temp)
        .filter(|(p, _)| keep(p))
        .filter_map(|(p, _)| {
            let (size, newest) = measure(&p);
            let old = newest
                .and_then(|n| now.duration_since(n).ok())
                .is_some_and(|d| d >= DAY);
            old.then_some(Item { path: p, size })
        })
        .collect();
    out.extend(suggestion(
        Kind::Temp,
        "Temporary files",
        format!("Leftovers in {}. Anything changed in the last 24 hours is left alone, and files still in use are skipped.", places.temp.display()),
        temp,
    ));

    let dumps: Vec<Item> = entries(&places.crash_dumps)
        .filter(|(p, _)| keep(p))
        .map(|(p, _)| Item {
            size: measure(&p).0,
            path: p,
        })
        .collect();
    out.extend(suggestion(
        Kind::CrashDumps,
        "Crash dumps",
        "Memory dumps written when a program crashed. Only useful when you report that crash."
            .into(),
        dumps,
    ));

    let age = DAY * installer_age_days as u32;
    let installers: Vec<Item> = entries(&places.downloads)
        .filter(|(p, m)| {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            m.is_file()
                && matches!(ext.as_str(), "exe" | "msi" | "msix" | "msixbundle" | "appx")
                && older_than(m, now, age)
                && keep(p)
        })
        .map(|(p, m)| Item {
            path: p,
            size: m.len(),
        })
        .collect();
    out.extend(suggestion(
        Kind::Installers,
        "Old installers in Downloads",
        format!("Setup files in {} older than {installer_age_days} days. Installed programs do not need them.", places.downloads.display()),
        installers,
    ));
    out
}

/// `target` next to a `Cargo.toml`, `node_modules` next to a `package.json`, and `__pycache__`.
/// A tool rebuilds all of them when needed.
pub fn build_output(tree: &Tree, guard: &Guard) -> Option<Suggestion> {
    let mut items = Vec::new();
    let mut stack = vec![0u32];
    while let Some(id) = stack.pop() {
        for &c in &tree.dirs[id as usize].children {
            let d = &tree.dirs[c as usize];
            let marker = match d.name.to_lowercase().as_str() {
                "target" => Some("Cargo.toml"),
                "node_modules" => Some("package.json"),
                "__pycache__" => None,
                _ => {
                    stack.push(c);
                    continue;
                }
            };
            let path = tree.path(c);
            let parent = path.parent().unwrap_or(&path);
            if marker.is_none_or(|m| parent.join(m).is_file()) && !guard.is_protected(&path) {
                // Nothing inside a build folder is listed on its own.
                items.push(Item { path, size: d.size });
            } else {
                stack.push(c);
            }
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    suggestion(
        Kind::Build,
        "Build output",
        "Rust target, node_modules and __pycache__ folders found by the scan. Running the build or install again brings them back.".into(),
        items,
    )
}

pub fn recycle_bin(size: u64, count: u64) -> Option<Suggestion> {
    (size > 0).then(|| Suggestion {
        kind: Kind::RecycleBin,
        title: "Recycle Bin",
        why: format!("{count} items already deleted. Emptying it removes them for good."),
        size,
        items: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{self, Options};
    use std::fs::{self, File};
    use std::sync::atomic::AtomicBool;

    fn write(p: &Path, n: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; n]).unwrap();
    }

    fn age(p: &Path, days: u64) {
        let f = File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - DAY * days as u32)
            .unwrap();
    }

    #[test]
    fn known_places() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        let places = Places {
            temp: r.join("temp"),
            crash_dumps: r.join("dumps"),
            downloads: r.join("dl"),
        };
        write(&places.temp.join("old.tmp"), 10);
        age(&places.temp.join("old.tmp"), 3);
        write(&places.temp.join("new.tmp"), 10);
        write(&places.temp.join("olddir/x.tmp"), 5);
        write(&places.temp.join("busy/old.tmp"), 7);
        age(&places.temp.join("busy/old.tmp"), 3);
        write(&places.temp.join("busy/inner/fresh.tmp"), 1);
        write(&places.downloads.join("setup.exe"), 100);
        age(&places.downloads.join("setup.exe"), 40);
        write(&places.downloads.join("fresh.msi"), 100);
        write(&places.downloads.join("photo.jpg"), 100);
        age(&places.downloads.join("photo.jpg"), 400);

        let s = known(
            &places,
            30,
            SystemTime::now() + DAY * 2,
            &Guard::new(&[], &[]),
        );
        let temp = s.iter().find(|s| s.kind == Kind::Temp).unwrap();
        // Two days ahead, every temp entry is past the 24 hour mark.
        assert_eq!(temp.items.len(), 4);
        assert_eq!(temp.size, 33);
        assert!(!s.iter().any(|s| s.kind == Kind::CrashDumps));
        let inst = s.iter().find(|s| s.kind == Kind::Installers).unwrap();
        assert_eq!(inst.items.len(), 1);
        assert!(inst.items[0].path.ends_with("setup.exe"));

        let s = known(&places, 30, SystemTime::now(), &Guard::new(&[], &[]));
        let temp = s.iter().find(|s| s.kind == Kind::Temp).unwrap();
        assert_eq!(temp.items.len(), 1);
        assert!(temp.items[0].path.ends_with("old.tmp"));
    }

    #[test]
    fn build_folders_need_their_marker() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(&r.join("rs/Cargo.toml"), 1);
        write(&r.join("rs/target/debug/app.exe"), 1000);
        write(&r.join("game/target/level.dat"), 50);
        write(&r.join("web/package.json"), 1);
        write(&r.join("web/node_modules/a/package.json"), 1);
        write(&r.join("web/node_modules/a/node_modules/b/i.js"), 200);
        write(&r.join("py/__pycache__/m.pyc"), 30);

        let guard = Guard::new(&[], &[]);
        let opts = Options {
            top_files: 0,
            duplicate_min: u64::MAX,
            exclude: &[],
            guard: &guard,
        };
        let s = scan::run(r, &opts, &AtomicBool::new(false), |_, _, _| {});
        let b = build_output(&s.tree, &guard).unwrap();
        let paths: Vec<&PathBuf> = b.items.iter().map(|i| &i.path).collect();
        assert_eq!(
            paths,
            [
                &r.join("rs/target"),
                &r.join("web/node_modules"),
                &r.join("py/__pycache__")
            ]
        );
        assert_eq!(b.size, 1000 + 201 + 30);
    }

    #[test]
    fn recycle_bin_only_when_full() {
        assert!(recycle_bin(0, 0).is_none());
        assert_eq!(recycle_bin(10, 2).unwrap().size, 10);
    }
}
