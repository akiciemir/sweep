//! Finds files with the same content: same size first, then the first 16 KB, then the whole file.
//! Hard links of one file are one file, never a duplicate.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::shell;

const HEAD: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub size: u64,
    /// Sorted; the first one is the copy the UI keeps by default.
    pub paths: Vec<PathBuf>,
}

impl Group {
    /// Bytes freed by keeping one copy.
    pub fn wasted(&self) -> u64 {
        self.size * (self.paths.len() as u64).saturating_sub(1)
    }
}

fn hash(path: &PathBuf, limit: Option<usize>, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    let mut f = File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut left = limit.unwrap_or(usize::MAX);
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let want = buf.len().min(left);
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        left -= n;
    }
    Ok(*h.finalize().as_bytes())
}

/// `progress` gets bytes read so far and bytes that may need reading.
pub fn find(
    candidates: &[(u64, PathBuf)],
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Vec<Group> {
    let mut by_size: HashMap<u64, Vec<&PathBuf>> = HashMap::new();
    for (size, path) in candidates {
        by_size.entry(*size).or_default().push(path);
    }
    let mut same_size: Vec<(u64, Vec<&PathBuf>)> =
        by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    same_size.sort_by_key(|s| std::cmp::Reverse(s.0));
    let total: u64 = same_size.iter().map(|(s, v)| s * v.len() as u64).sum();
    let mut done = 0u64;
    let mut groups = Vec::new();

    for (size, paths) in same_size {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let count = paths.len() as u64;
        // Collapse hard links before reading anything.
        let mut ids = HashSet::new();
        let unique: Vec<&PathBuf> = paths
            .into_iter()
            .filter(
                |p| match File::open(p).ok().and_then(|f| shell::identity(&f)) {
                    Some(id) => ids.insert(id),
                    None => false,
                },
            )
            .collect();
        if unique.len() < 2 {
            done += size * count;
            continue;
        }
        let mut by_head: HashMap<[u8; 32], Vec<&PathBuf>> = HashMap::new();
        for p in unique.iter().copied() {
            if let Ok(h) = hash(p, Some(HEAD), cancel) {
                by_head.entry(h).or_default().push(p);
            }
        }
        for (_, same_head) in by_head.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut by_full: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for p in same_head {
                if size <= HEAD as u64 {
                    by_full.entry([0; 32]).or_default().push(p.clone());
                } else if let Ok(h) = hash(p, None, cancel) {
                    by_full.entry(h).or_default().push(p.clone());
                }
            }
            for (_, mut paths) in by_full.into_iter().filter(|(_, v)| v.len() > 1) {
                paths.sort();
                groups.push(Group { size, paths });
            }
        }
        done += size * count;
        progress(done, total);
    }
    groups.sort_by(|a, b| {
        b.wasted()
            .cmp(&a.wasted())
            .then_with(|| a.paths.cmp(&b.paths))
    });
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn groups_by_content_not_name() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let mut big2 = big.clone();
        *big2.last_mut().unwrap() ^= 1;
        let files = [
            ("a.bin", big.clone()),
            ("b.bin", big.clone()),
            ("c.bin", big2),
            ("d.txt", b"hello".to_vec()),
            ("e.txt", b"hello".to_vec()),
            ("f.txt", b"world".to_vec()),
        ];
        let mut cands = Vec::new();
        for (n, data) in &files {
            fs::write(r.join(n), data).unwrap();
            cands.push((data.len() as u64, r.join(n)));
        }
        fs::hard_link(r.join("a.bin"), r.join("link.bin")).unwrap();
        cands.push((big.len() as u64, r.join("link.bin")));

        let g = find(&cands, &AtomicBool::new(false), |_, _| {});
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].size, 100_000);
        assert_eq!(g[0].paths.len(), 2, "{:?}", g[0].paths);
        assert!(g[0].paths.contains(&r.join("b.bin")));
        assert!(!g[0].paths.contains(&r.join("c.bin")));
        assert_eq!(g[0].wasted(), 100_000);
        assert_eq!(g[1].paths, vec![r.join("d.txt"), r.join("e.txt")]);
    }
}
