//! Paths Sweep never offers to remove: system folders, program folders, drive roots,
//! the user profile itself and the files Windows keeps at a drive root.

use std::path::{Component, Path, PathBuf};

pub struct Guard {
    under: Vec<String>,
    exact: Vec<String>,
}

fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

impl Guard {
    pub fn from_env() -> Self {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
        let under = [
            "windir",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .iter()
        .filter_map(|n| var(n))
        .collect::<Vec<_>>();
        let exact = ["USERPROFILE", "PUBLIC"]
            .iter()
            .filter_map(|n| var(n))
            .collect::<Vec<_>>();
        Self::new(&under, &exact)
    }

    pub fn new(under: &[PathBuf], exact: &[PathBuf]) -> Self {
        Self {
            under: under
                .iter()
                .map(|p| key(p))
                .filter(|k| !k.is_empty())
                .collect(),
            exact: exact
                .iter()
                .map(|p| key(p))
                .filter(|k| !k.is_empty())
                .collect(),
        }
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        let comps: Vec<Component> = path.components().collect();
        let normal = comps
            .iter()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        if normal == 0 {
            return true;
        }
        if normal == 1 {
            // Files and folders Windows keeps at the drive root.
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if name.starts_with('$')
                || matches!(
                    name.as_str(),
                    "system volume information"
                        | "pagefile.sys"
                        | "hiberfil.sys"
                        | "swapfile.sys"
                        | "dumpstack.log.tmp"
                        | "recovery"
                        | "boot"
                        | "bootmgr"
                        | "users"
                        | "documents and settings"
                )
            {
                return true;
            }
        }
        let k = key(path);
        self.exact.contains(&k)
            || self
                .under
                .iter()
                .any(|u| k == *u || (k.starts_with(u.as_str()) && k[u.len()..].starts_with('\\')))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards() {
        let g = Guard::new(
            &["C:\\Windows".into(), "C:\\Program Files".into()],
            &["C:\\Users\\a".into()],
        );
        for p in [
            "C:\\",
            "D:\\",
            "C:\\pagefile.sys",
            "C:\\$Recycle.Bin",
            "C:\\System Volume Information",
            "C:\\Users",
            "C:\\Windows",
            "c:\\windows\\System32\\x.dll",
            "C:\\Program Files\\App",
            "C:\\Users\\A",
        ] {
            assert!(g.is_protected(Path::new(p)), "{p}");
        }
        for p in [
            "C:\\Windows.old",
            "C:\\Program Files Old\\x",
            "C:\\Users\\a\\Downloads\\x.iso",
            "C:\\Users\\a\\Downloads",
            "D:\\games",
            "C:\\temp",
        ] {
            assert!(!g.is_protected(Path::new(p)), "{p}");
        }
    }
}
