//! The operating system's change notices for one folder. Windows is read directly: a full notice buffer is reported
//! there only as an empty answer, which the `notify` crate does not pass on.

use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug)]
pub enum Notice {
    /// A file or folder under the root was written, created, removed or renamed.
    Changed { path: PathBuf, appeared: bool },
    /// Notices were lost.
    Lost,
    /// Reading this folder failed, and its watch is over.
    Ended(PathBuf),
}

pub type Sink = Arc<dyn Fn(Notice) + Send + Sync>;

/// The disk and the number on it, the same for one folder whatever its name; `None` for no folder.
pub fn folder_id(path: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    return windows::folder_id(path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
    }
}

/// Watches `root` until it is gone. False when it cannot be watched.
#[cfg(windows)]
pub fn watch(root: &Path, recursive: bool, sink: Sink) -> bool {
    windows::watch(root, recursive, sink)
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, ReadDirectoryChangesW, BY_HANDLE_FILE_INFORMATION, FILE_ACTION_ADDED, FILE_ACTION_RENAMED_NEW_NAME, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
        FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    use super::{Notice, Sink};

    /// In 4-byte words, which gives the alignment the records need. 64 KiB is the most a network folder accepts.
    const BUFFER_WORDS: usize = 16 * 1024;
    /// `NextEntryOffset`, `Action` and `FileNameLength`, four bytes each, come before the name.
    const HEADER_BYTES: usize = 12;

    struct Folder(HANDLE);
    // SAFETY: the handle is used by the one thread it is moved to.
    unsafe impl Send for Folder {}

    impl Drop for Folder {
        fn drop(&mut self) {
            // SAFETY: the handle was opened here and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(folder: &Path) -> Option<Folder> {
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` ends with a zero and outlives the call.
        let handle = unsafe {
            CreateFileW(wide.as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, ptr::null_mut())
        };
        (handle != INVALID_HANDLE_VALUE).then_some(Folder(handle))
    }

    pub fn folder_id(path: &Path) -> Option<(u64, u64)> {
        let folder = open(path)?;
        // SAFETY: the structure is plain numbers, filled by the call for an open handle.
        unsafe {
            let mut found: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            let read = GetFileInformationByHandle(folder.0, &mut found);
            (read != 0).then(|| (found.dwVolumeSerialNumber.into(), (u64::from(found.nFileIndexHigh) << 32) | u64::from(found.nFileIndexLow)))
        }
    }

    pub fn watch(root: &Path, recursive: bool, sink: Sink) -> bool {
        let Some(folder) = open(root) else { return false };
        let root = root.to_path_buf();
        std::thread::Builder::new()
            .name("cache-watch".into())
            .spawn(move || {
                let folder = folder;
                let mut buffer = vec![0u32; BUFFER_WORDS];
                let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_CREATION;
                loop {
                    let mut length = 0u32;
                    // SAFETY: the buffer is BUFFER_WORDS * 4 bytes and lives across the synchronous call.
                    let read = unsafe {
                        ReadDirectoryChangesW(folder.0, buffer.as_mut_ptr().cast(), (BUFFER_WORDS * 4) as u32, i32::from(recursive), filter, &mut length, ptr::null_mut(), None)
                    };
                    if read == 0 {
                        return sink(Notice::Ended(root));
                    }
                    if length == 0 {
                        sink(Notice::Lost);
                        continue;
                    }
                    let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_le_bytes()).take(length as usize).collect();
                    let word = |at: usize| bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    let mut at = 0;
                    loop {
                        let (next, action, size) = (word(at) as usize, word(at + 4), word(at + 8) as usize);
                        let name = bytes.get(at + HEADER_BYTES..at + HEADER_BYTES + size).unwrap_or_default();
                        let units: Vec<u16> = name.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
                        let appeared = action == FILE_ACTION_ADDED || action == FILE_ACTION_RENAMED_NEW_NAME;
                        sink(Notice::Changed { path: root.join(OsString::from_wide(&units)), appeared });
                        if next == 0 {
                            break;
                        }
                        at += next;
                    }
                }
            })
            .is_ok()
    }
}

#[cfg(not(windows))]
pub fn watch(root: &Path, recursive: bool, sink: Sink) -> bool {
    use notify::{EventKind, RecursiveMode, Watcher};

    let handler = move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return sink(Notice::Lost) };
        if event.need_rescan() {
            return sink(Notice::Lost);
        }
        let appeared = matches!(event.kind, EventKind::Create(_) | EventKind::Modify(notify::event::ModifyKind::Name(_)));
        if !matches!(event.kind, EventKind::Access(_)) {
            event.paths.into_iter().for_each(|path| sink(Notice::Changed { path, appeared }));
        }
    };
    let Ok(mut watcher) = notify::recommended_watcher(handler) else { return false };
    let mode = if recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
    let watching = watcher.watch(root, mode).is_ok();
    // Dropping it would end the watch, which lasts as long as the process.
    std::mem::forget(watcher);
    watching
}
