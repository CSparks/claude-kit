//! Whether a path word names the same file, or a folder holding it, as a script, through links.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::shell_segments::to_path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptIdentity {
    /// The script's real path: every link followed, a missing tail kept.
    pub real: String,
    /// `device:inode` when the file exists (a hard link shares it), else empty.
    pub inode: String,
}

fn folded(path: &str, env: &Env) -> String {
    if env.is_windows() { path.to_lowercase() } else { path.to_string() }
}

/// Two real paths compared the way the platform compares names.
pub fn same_real_path(a: &str, b: &str, env: &Env) -> bool {
    folded(a, env) == folded(b, env)
}

/// The real path of any word, resolved from `cwd`.
pub fn real_path(path: &str, cwd: &str, env: &Env) -> String {
    let style = Style::native();
    let absolute = jspath::resolve(style, cwd, &[&to_path(path, env)]);
    let mut tail: Vec<String> = Vec::new();
    let mut probe = absolute.clone();
    while !Path::new(&probe).exists() {
        let up = jspath::dirname(style, &probe);
        if up == probe {
            return absolute;
        }
        tail.insert(0, jspath::basename(style, &probe).to_string());
        probe = up;
    }
    let Some(real) = jspath::realpath(&probe) else { return absolute };
    let parts: Vec<&str> = tail.iter().map(String::as_str).collect();
    jspath::resolve(style, &real, &parts)
}

#[cfg(unix)]
fn file_index(path: &str) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    meta.is_file().then(|| (meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn file_index(path: &str) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    /// `BY_HANDLE_FILE_INFORMATION`: attributes, three times, volume, size, links and the file index.
    #[repr(C)]
    #[derive(Default)]
    struct Information {
        attributes: u32,
        times: [u32; 6],
        volume: u32,
        size: [u32; 2],
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(file: *mut std::ffi::c_void, information: *mut Information) -> i32;
    }
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    // No access asked: a file another process holds still answers.
    let file = std::fs::OpenOptions::new().access_mode(0).open(path).ok()?;
    let mut information = Information::default();
    // SAFETY: the handle is open for the whole call and `information` has the layout the call fills.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) };
    let index = (u64::from(information.index_high) << 32) | u64::from(information.index_low);
    (ok != 0).then(|| (u64::from(information.volume), index))
}

fn inode_of(path: &str) -> String {
    match file_index(path) {
        Some((device, inode)) if inode != 0 => format!("{device}:{inode}"),
        _ => String::new(),
    }
}

pub fn script_identity(script: &str, cwd: &str, env: &Env) -> ScriptIdentity {
    let real = real_path(script, cwd, env);
    let inode = inode_of(&real);
    ScriptIdentity { real, inode }
}

/// The word is the script, a folder above it, or a hard link of it.
pub fn alias_of(word: &str, identity: &ScriptIdentity, cwd: &str, env: &Env) -> bool {
    let real = real_path(word, cwd, env);
    let sep = Style::native().sep();
    let folder = if real.ends_with(sep) { real.clone() } else { format!("{real}{sep}") };
    same_real_path(&real, &identity.real, env)
        || folded(&identity.real, env).starts_with(&folded(&folder, env))
        || (!identity.inode.is_empty() && inode_of(&real) == identity.inode)
}
