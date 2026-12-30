//! A folder only this user can write, for kit state another local user must never plant into. The base is
//! `CLAUDE_KIT_TURN_STATE` when it passes the checks, else `~/.claude/claude-kit-state`.

use std::fs::{self, OpenOptions};
use std::io::Write;

use crate::env::Env;
use crate::jspath::{self, Style};

const STATE_ENV: &str = "CLAUDE_KIT_TURN_STATE";
const TEMP_RANDOM_BYTES: usize = 6;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The user this process runs as; `None` on Windows.
pub fn user_id() -> Option<u32> {
    // SAFETY: getuid reads the process's user id and cannot fail.
    #[cfg(unix)]
    return Some(unsafe { libc::getuid() });
    #[cfg(not(unix))]
    None
}

#[cfg(unix)]
fn owned_and_closed(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    Some(meta.uid()) == user_id() && meta.mode() & 0o022 == 0
}

#[cfg(not(unix))]
fn owned_and_closed(_meta: &fs::Metadata) -> bool {
    true
}

#[cfg(unix)]
fn handle_matches(dir: &str, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let opened = OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(dir);
    opened
        .and_then(|file| file.metadata())
        .is_ok_and(|seen| seen.dev() == meta.dev() && seen.ino() == meta.ino() && owned_and_closed(&seen))
}

#[cfg(not(unix))]
fn handle_matches(_dir: &str, _meta: &fs::Metadata) -> bool {
    true
}

/// Makes `dir` when it is missing. False for a link, and for a folder another user owns or may write into.
pub fn safe_folder(dir: &str) -> bool {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).is_ok()
        && fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir() && owned_and_closed(&meta) && handle_matches(dir, &meta))
}

fn base(env: &Env) -> Option<String> {
    if let Some(named) = env.non_empty(STATE_ENV) {
        if safe_folder(named) {
            return Some(named.to_string());
        }
    }
    let claude = join(&[&env.home_dir(), ".claude"]);
    let state = join(&[&claude, "claude-kit-state"]);
    (safe_folder(&claude) && safe_folder(&state)).then_some(state)
}

/// The named folder under the private base, "" when no safe base exists.
pub fn private_dir(name: &str, env: &Env) -> String {
    base(env).map(|root| join(&[&root, name])).filter(|dir| safe_folder(dir)).unwrap_or_default()
}

/// True when a new file was created and written; false when anything stood there.
pub fn write_exclusive(file: &str, text: &str) -> bool {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let Ok(mut handle) = options.open(file) else { return false };
    let Ok(meta) = handle.metadata() else { return false };
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
        return false;
    }
    meta.is_file() && owned_and_closed(&meta) && handle.write_all(text.as_bytes()).is_ok()
}

/// A file to lock, made when it is missing; `None` for a link or anything else that is no file. A lock ends with the
/// handle, and with the process that holds it.
pub fn open_to_lock(file: &str) -> Option<fs::File> {
    if fs::symlink_metadata(file).is_ok_and(|meta| !meta.is_file()) {
        return None;
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    options.open(file).ok()
}

/// Writes a fresh random file in `dir`, then renames it over `name`.
pub fn write_replacing(dir: &str, name: &str, text: &str) -> bool {
    let mut random = [0u8; TEMP_RANDOM_BYTES];
    if getrandom::getrandom(&mut random).is_err() {
        return false;
    }
    let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let temp = join(&[dir, &format!(".{name}.{hex}.tmp")]);
    if !write_exclusive(&temp, text) {
        return false;
    }
    if fs::rename(&temp, join(&[dir, name])).is_ok() {
        return true;
    }
    let _ = fs::remove_file(&temp);
    false
}

/// The text of a regular file, never read through a link; "" otherwise.
pub fn read_private(file: &str) -> String {
    if !fs::symlink_metadata(file).is_ok_and(|meta| meta.is_file()) {
        return String::new();
    }
    fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}
