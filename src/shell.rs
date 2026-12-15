//! Windows shell helpers: Recycle Bin, drives, open and reveal, file identity.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, GetCompressedFileSizeW, GetDiskFreeSpaceExW,
    GetFileInformationByHandle, GetLogicalDrives, INVALID_FILE_SIZE,
};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHFILEOPSTRUCTW,
    SHFileOperationW, SHQUERYRBINFO, SHQueryRecycleBinW, ShellExecuteW,
};

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// Sends a file or folder to the Recycle Bin. When Windows can only delete it for good
/// (too big for the bin, or a drive without one) it asks the user first.
pub fn recycle(path: &Path) -> io::Result<()> {
    // pFrom is a list of paths ending in an extra NUL.
    let mut from = wide(path);
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags =
        (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING)
            as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted != 0 {
        return Err(io::Error::other("cancelled"));
    }
    if code != 0 {
        return Err(io::Error::other(format!(
            "Windows refused it (code {code:#x})"
        )));
    }
    Ok(())
}

/// Bytes and item count in the Recycle Bin of every drive.
pub fn recycle_bin() -> (u64, u64) {
    let mut info: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } != 0 {
        return (0, 0);
    }
    (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
}

/// Deletes everything in the Recycle Bin for good. The caller asks the user first.
pub fn empty_recycle_bin() -> io::Result<()> {
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    let code = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) };
    // An already empty bin answers E_UNEXPECTED.
    if code != 0 && code != 0x8000FFFFu32 as i32 {
        return Err(io::Error::other(format!(
            "Windows refused it (code {code:#x})"
        )));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: PathBuf,
    pub total: u64,
    pub free: u64,
}

pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = PathBuf::from(format!("{}:\\", (b'A' + i as u8) as char));
            let (total, free) = space(&root)?;
            Some(Drive { root, total, free })
        })
        .collect()
}

/// Total and free bytes of the drive holding `path`; None for an empty card reader.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let p = wide(path);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(p.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0 && total > 0).then_some((total, free))
}

/// Bytes a sparse or compressed file really takes on disk.
pub fn allocated(path: &Path) -> Option<u64> {
    let p = wide(path);
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(p.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return None;
    }
    Some((u64::from(high) << 32) | u64::from(low))
}

/// Volume and file index: two paths with the same identity are one file (a hard link).
pub fn identity(file: &std::fs::File) -> Option<(u32, u64)> {
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    (ok != 0).then(|| {
        (
            info.dwVolumeSerialNumber,
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    })
}

pub fn open(path: &Path) {
    let file = wide(path);
    let verb = wide("open");
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
}

/// Opens Explorer with the item selected.
pub fn reveal(path: &Path) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycle_and_identity() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a.txt");
        std::fs::write(&a, b"x").unwrap();
        let b = t.path().join("b.txt");
        std::fs::hard_link(&a, &b).unwrap();
        let ia = identity(&std::fs::File::open(&a).unwrap()).unwrap();
        let ib = identity(&std::fs::File::open(&b).unwrap()).unwrap();
        assert_eq!(ia, ib);

        let c = t.path().join("c.txt");
        std::fs::write(&c, b"y").unwrap();
        assert_ne!(identity(&std::fs::File::open(&c).unwrap()).unwrap(), ia);
        assert!(!drives().is_empty());
    }

    #[test]
    #[ignore = "leaves a 1-byte file in the real Recycle Bin"]
    fn recycles() {
        let t = tempfile::tempdir().unwrap();
        let c = t.path().join("sweep-test.txt");
        std::fs::write(&c, b"y").unwrap();
        recycle(&c).unwrap();
        assert!(!c.exists());
    }
}
