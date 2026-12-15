//! Walks a folder once and keeps folder totals, the largest files and the files worth
//! checking for duplicates. Files themselves are not stored, so a whole drive fits in memory.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crate::protect::Guard;

const REPARSE_POINT: u32 = 0x400;
const SPARSE: u32 = 0x200;
const COMPRESSED: u32 = 0x800;
// OneDrive and other cloud files whose data is not on this disk.
const NOT_LOCAL: u32 = 0x1000 | 0x40000 | 0x400000;
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub struct Dir {
    pub name: Box<str>,
    pub parent: u32,
    pub children: Vec<u32>,
    /// Bytes and files in this folder and everything below it.
    pub size: u64,
    pub files: u64,
    /// Some entry below could not be read.
    pub denied: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileHit {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

pub struct Options<'a> {
    pub top_files: usize,
    pub duplicate_min: u64,
    pub exclude: &'a [PathBuf],
    pub guard: &'a Guard,
}

#[derive(Default)]
pub struct Tree {
    pub root: PathBuf,
    pub dirs: Vec<Dir>,
}

pub struct Scan {
    pub tree: Tree,
    /// Largest first.
    pub largest: Vec<FileHit>,
    /// Size and path of every file big enough to check for duplicates, system folders left out.
    pub candidates: Vec<(u64, PathBuf)>,
    pub unreadable: u64,
    pub took: Duration,
    pub cancelled: bool,
}

/// `progress` gets files and bytes seen so far and the folder being read, about ten times a second.
pub fn run(
    root: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64, &Path),
) -> Scan {
    let start = Instant::now();
    let exclude: Vec<String> = opts.exclude.iter().map(|p| lower(p)).collect();
    let mut tree = Tree {
        root: root.to_path_buf(),
        dirs: vec![Dir {
            name: "".into(),
            parent: NONE,
            children: Vec::new(),
            size: 0,
            files: 0,
            denied: false,
        }],
    };
    let mut heap: BinaryHeap<Reverse<(u64, PathBuf, Option<SystemTime>)>> = BinaryHeap::new();
    let mut candidates = Vec::new();
    let mut unreadable = 0;
    let (mut seen_files, mut seen_bytes) = (0u64, 0u64);
    let mut last_report = Instant::now();
    let mut stack: Vec<(u32, PathBuf, bool)> =
        vec![(0, root.to_path_buf(), opts.guard.is_protected(root))];

    while let Some((id, path, protected)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if last_report.elapsed() > Duration::from_millis(100) {
            progress(seen_files, seen_bytes, &path);
            last_report = Instant::now();
        }
        let Ok(entries) = std::fs::read_dir(&path) else {
            tree.dirs[id as usize].denied = true;
            unreadable += 1;
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                tree.dirs[id as usize].denied = true;
                unreadable += 1;
                continue;
            };
            // On Windows this comes from the directory listing, no extra disk access.
            let Ok(meta) = entry.metadata() else {
                unreadable += 1;
                continue;
            };
            let attrs = meta.file_attributes();
            let child = entry.path();
            if meta.is_dir() {
                // Junctions and symlinks point at folders counted elsewhere.
                if attrs & REPARSE_POINT != 0 {
                    continue;
                }
                if !exclude.is_empty() && exclude.contains(&lower(&child)) {
                    continue;
                }
                let cid = tree.dirs.len() as u32;
                tree.dirs.push(Dir {
                    name: entry.file_name().to_string_lossy().into(),
                    parent: id,
                    children: Vec::new(),
                    size: 0,
                    files: 0,
                    denied: false,
                });
                tree.dirs[id as usize].children.push(cid);
                let p = protected || opts.guard.is_protected(&child);
                stack.push((cid, child, p));
            } else {
                let size = on_disk(&child, attrs, meta.len());
                let d = &mut tree.dirs[id as usize];
                d.size += size;
                d.files += 1;
                seen_files += 1;
                seen_bytes += size;
                if opts.top_files > 0
                    && (heap.len() < opts.top_files || heap.peek().is_some_and(|m| size > m.0.0))
                {
                    heap.push(Reverse((size, child.clone(), meta.modified().ok())));
                    if heap.len() > opts.top_files {
                        heap.pop();
                    }
                }
                // Duplicates compare content by the real length; reading a cloud file would download it.
                let len = meta.len();
                if len >= opts.duplicate_min && attrs & NOT_LOCAL == 0 && !protected {
                    candidates.push((len, child));
                }
            }
        }
    }

    // Children always come after their parent, so one backwards pass sums the totals.
    for i in (1..tree.dirs.len()).rev() {
        let (size, files, denied, parent) = {
            let d = &tree.dirs[i];
            (d.size, d.files, d.denied, d.parent)
        };
        let p = &mut tree.dirs[parent as usize];
        p.size += size;
        p.files += files;
        p.denied |= denied;
    }

    let mut largest: Vec<FileHit> = heap
        .into_iter()
        .map(|Reverse((size, path, modified))| FileHit {
            path,
            size,
            modified,
        })
        .collect();
    largest.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));

    Scan {
        tree,
        largest,
        candidates,
        unreadable,
        took: start.elapsed(),
        cancelled: cancel.load(Ordering::Relaxed),
    }
}

/// Sparse and compressed files use less disk than their length; cloud-only files use none.
fn on_disk(path: &Path, attrs: u32, len: u64) -> u64 {
    if attrs & NOT_LOCAL != 0 {
        0
    } else if attrs & (SPARSE | COMPRESSED) != 0 {
        crate::shell::allocated(path).unwrap_or(len)
    } else {
        len
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

impl Tree {
    pub fn path(&self, id: u32) -> PathBuf {
        let mut names = Vec::new();
        let mut cur = id;
        while cur != 0 && cur != NONE {
            names.push(&*self.dirs[cur as usize].name);
            cur = self.dirs[cur as usize].parent;
        }
        let mut p = self.root.clone();
        for n in names.iter().rev() {
            p.push(n);
        }
        p
    }

    /// The folder id for `path`, matching names without regard to case.
    pub fn find(&self, path: &Path) -> Option<u32> {
        let same =
            |a: &std::ffi::OsStr, b: &str| a.to_string_lossy().to_lowercase() == b.to_lowercase();
        let mut rest = path.components();
        for rc in self.root.components() {
            if !same(rest.next()?.as_os_str(), &rc.as_os_str().to_string_lossy()) {
                return None;
            }
        }
        let mut cur = 0u32;
        for comp in rest {
            if let Component::Normal(name) = comp {
                cur = *self.dirs[cur as usize]
                    .children
                    .iter()
                    .find(|&&c| same(name, &self.dirs[c as usize].name))?;
            }
        }
        Some(cur)
    }

    /// Children of a folder, largest first.
    pub fn sorted_children(&self, id: u32) -> Vec<u32> {
        let mut c = self.dirs[id as usize].children.clone();
        c.sort_by(|a, b| {
            self.dirs[*b as usize]
                .size
                .cmp(&self.dirs[*a as usize].size)
        });
        c
    }

    /// Takes bytes and files off a folder and all folders above it.
    pub fn subtract(&mut self, id: u32, bytes: u64, files: u64) {
        let mut cur = id;
        while cur != NONE {
            let d = &mut self.dirs[cur as usize];
            d.size = d.size.saturating_sub(bytes);
            d.files = d.files.saturating_sub(files);
            cur = d.parent;
        }
    }

    /// Forgets a removed path: a folder leaves the tree, a file leaves its folder's total.
    pub fn forget(&mut self, path: &Path, size: u64) {
        if let Some(id) = self.find(path).filter(|&id| id != 0) {
            let (bytes, files, parent) = {
                let d = &self.dirs[id as usize];
                (d.size, d.files, d.parent)
            };
            self.subtract(parent, bytes, files);
            self.dirs[parent as usize].children.retain(|&c| c != id);
        } else if let Some(parent) = path.parent().and_then(|p| self.find(p)) {
            self.subtract(parent, size, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, n: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![7u8; n]).unwrap();
    }

    #[test]
    fn totals_largest_and_candidates() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(&r.join("a.bin"), 100);
        write(&r.join("sub/b.bin"), 300);
        write(&r.join("sub/deep/c.bin"), 50);
        write(&r.join("skip/d.bin"), 1000);
        fs::create_dir_all(r.join("empty")).unwrap();

        let guard = Guard::new(&[], &[]);
        let exclude = vec![r.join("SKIP")];
        let opts = Options {
            top_files: 2,
            duplicate_min: 60,
            exclude: &exclude,
            guard: &guard,
        };
        let s = run(r, &opts, &AtomicBool::new(false), |_, _, _| {});

        assert_eq!(s.tree.dirs[0].size, 450);
        assert_eq!(s.tree.dirs[0].files, 3);
        let sub = s.tree.find(&r.join("SUB")).unwrap();
        assert_eq!(s.tree.dirs[sub as usize].size, 350);
        assert_eq!(s.tree.path(sub), r.join("sub"));
        let deep = s.tree.find(&r.join("sub").join("deep")).unwrap();
        assert_eq!(s.tree.dirs[deep as usize].size, 50);
        assert!(s.tree.find(&r.join("skip")).is_none());

        let sizes: Vec<u64> = s.largest.iter().map(|f| f.size).collect();
        assert_eq!(sizes, [300, 100]);
        let mut c: Vec<u64> = s.candidates.iter().map(|c| c.0).collect();
        c.sort();
        assert_eq!(c, [100, 300]);

        let kids = s.tree.sorted_children(0);
        assert_eq!(&*s.tree.dirs[kids[0] as usize].name, "sub");
    }

    #[test]
    fn forget_updates_totals() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(&r.join("x/a.bin"), 10);
        write(&r.join("x/y/b.bin"), 20);
        let guard = Guard::new(&[], &[]);
        let opts = Options {
            top_files: 10,
            duplicate_min: 1,
            exclude: &[],
            guard: &guard,
        };
        let mut s = run(r, &opts, &AtomicBool::new(false), |_, _, _| {});
        assert_eq!(s.tree.dirs[0].size, 30);

        s.tree.forget(&r.join("x/a.bin"), 10);
        assert_eq!(s.tree.dirs[0].size, 20);
        s.tree.forget(&r.join("x").join("y"), 0);
        assert_eq!(s.tree.dirs[0].size, 0);
        assert!(s.tree.find(&r.join("x").join("y")).is_none());
    }

    #[test]
    fn sparse_files_count_what_they_use() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("sparse.bin");
        let file = fs::File::create(&f).unwrap();
        let out = std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(&f)
            .output()
            .unwrap();
        file.set_len(1 << 30).unwrap();
        drop(file);
        let guard = Guard::new(&[], &[]);
        let opts = Options {
            top_files: 1,
            duplicate_min: 1,
            exclude: &[],
            guard: &guard,
        };
        let s = run(t.path(), &opts, &AtomicBool::new(false), |_, _, _| {});
        if out.status.success() {
            assert!(s.tree.dirs[0].size < 1 << 20, "{}", s.tree.dirs[0].size);
        }
        assert_eq!(s.candidates[0].0, 1 << 30);
    }

    #[test]
    fn protected_folders_give_no_candidates() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        write(&r.join("sys/a.bin"), 10);
        write(&r.join("own/a.bin"), 10);
        let guard = Guard::new(&[r.join("sys")], &[]);
        let opts = Options {
            top_files: 10,
            duplicate_min: 1,
            exclude: &[],
            guard: &guard,
        };
        let s = run(r, &opts, &AtomicBool::new(false), |_, _, _| {});
        assert_eq!(s.candidates.len(), 1);
        assert!(s.candidates[0].1.starts_with(r.join("own")));
    }
}
