//! The one-use stamp that lets the main thread's `claims --release` run (hooks/lib/claims-stamp.mjs, KIT-T1288).
//! `scripts/claims.mjs` consumes it: a file under `<turn state>/claims-stamps` naming the agent id and the time.

use std::fs;
use std::time::{Duration, UNIX_EPOCH};

use kit_base::jspath::{self, Style};
use kit_base::private_dir::write_exclusive;
use kit_base::{jstext, Env};
use kit_store::turn_state::{state_dir, TurnStore};
use serde_json::json;

pub const STAMP_ENV: &str = "CLAUDE_KIT_CLAIMS_STAMP";
const STAMP_TTL_MS: i64 = 60_000;
const STAMP_DIR: &str = "claims-stamps";
const NONCE_BYTES: usize = 16;

#[cfg(unix)]
fn user_id() -> Option<u32> {
    // SAFETY: getuid reads the process's user id and cannot fail.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn user_id() -> Option<u32> {
    None
}

/// The stamps folder inside the verified private state folder.
fn stamp_dir(env: &Env) -> Option<String> {
    let uid = user_id();
    let turns = TurnStore { dir: state_dir(env, uid), uid, dry_run: false };
    let dir = jspath::join(Style::native(), &[&turns.private_dir(true)?, STAMP_DIR]);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir).ok()?;
    let meta = fs::symlink_metadata(&dir).ok()?;
    #[cfg(unix)]
    if Some(std::os::unix::fs::MetadataExt::uid(&meta)) != uid {
        return None;
    }
    meta.is_dir().then_some(dir)
}

fn sweep(dir: &str, now_ms: i64) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let stale = UNIX_EPOCH + Duration::from_millis(u64::try_from(now_ms - STAMP_TTL_MS).unwrap_or(0));
    for entry in entries.flatten() {
        if entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at < stale) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// A one-use nonce for `id`. An error leaves the call unstamped, so the release stays refused.
pub fn issue_stamp(id: &str, env: &Env, now_ms: i64) -> Result<String, String> {
    let dir = stamp_dir(env).ok_or("claims stamp: the turn state folder is not a private directory of this user")?;
    sweep(&dir, now_ms);
    let mut bytes = [0u8; NONCE_BYTES];
    getrandom::getrandom(&mut bytes).map_err(|error| format!("claims stamp: {error}"))?;
    let nonce: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let file = jspath::join(Style::native(), &[&dir, &format!("{nonce}.json")]);
    if !write_exclusive(&file, &jstext::to_json(&json!({ "id": id, "at": now_ms }))) {
        return Err(format!("claims stamp: {file} could not be written"));
    }
    Ok(nonce)
}

/// The command with the nonce exported in its shell's syntax.
pub fn stamped_command(command: &str, tool: &str, nonce: &str) -> String {
    if tool == "PowerShell" {
        format!("$env:{STAMP_ENV} = '{nonce}'; {command}")
    } else {
        format!("export {STAMP_ENV}='{nonce}'; {command}")
    }
}
