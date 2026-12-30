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
pub(crate) fn stamp_dir(env: &Env) -> Option<String> {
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

pub(crate) fn sweep(dir: &str, now_ms: i64) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let stale = UNIX_EPOCH + Duration::from_millis(u64::try_from(now_ms - STAMP_TTL_MS).unwrap_or(0));
    for entry in entries.flatten() {
        if entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at < stale) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn new_nonce() -> Result<String, String> {
    let mut bytes = [0u8; NONCE_BYTES];
    getrandom::getrandom(&mut bytes).map_err(|error| format!("claims stamp: {error}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// A one-use nonce for `id`. An error leaves the call unstamped, so the release stays refused.
pub fn issue_stamp(id: &str, env: &Env, now_ms: i64) -> Result<String, String> {
    let dir = stamp_dir(env).ok_or("claims stamp: the turn state folder is not a private directory of this user")?;
    sweep(&dir, now_ms);
    let nonce = new_nonce()?;
    let file = jspath::join(Style::native(), &[&dir, &format!("{nonce}.json")]);
    if !write_exclusive(&file, &jstext::to_json(&json!({ "id": id, "at": now_ms }))) {
        return Err(format!("claims stamp: {file} could not be written"));
    }
    Ok(nonce)
}

/// What a stamped command opens with, up to the nonce.
fn opening(tool: &str) -> String {
    if tool == "PowerShell" {
        format!("$env:{STAMP_ENV} = '")
    } else {
        format!("export {STAMP_ENV}='")
    }
}

/// The command with the nonce exported in its shell's syntax.
pub fn stamped_command(command: &str, tool: &str, nonce: &str) -> String {
    format!("{}{nonce}'; {command}", opening(tool))
}

fn is_nonce(text: &str) -> bool {
    text.len() == NONCE_BYTES * 2 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Spends the stamp under `nonce`: true once, for a fresh one of `id`. One read is gone, whatever it held; one that cannot
/// be removed does not count.
pub fn consume_stamp(nonce: &str, id: &str, env: &Env, now_ms: i64) -> bool {
    let Some(dir) = Some(nonce).filter(|nonce| is_nonce(nonce)).and_then(|_| stamp_dir(env)) else { return false };
    let file = jspath::join(Style::native(), &[&dir, &format!("{nonce}.json")]);
    let Some(stamp) = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()) else { return false };
    fs::remove_file(&file).is_ok() && stamp["id"] == id && stamp["at"].as_i64().is_some_and(|at| is_fresh(at, now_ms))
}

pub(crate) fn is_fresh(at: i64, now_ms: i64) -> bool {
    at <= now_ms && now_ms - at <= STAMP_TTL_MS
}

/// Whether `command` already carries an unused stamp for `id`: a stamped call sent again must pass as sent, since auto
/// mode takes no changed input.
pub fn carries_stamp(command: &str, tool: &str, id: &str, env: &Env, now_ms: i64) -> bool {
    let Some(nonce) = command.strip_prefix(&opening(tool)).and_then(|rest| rest.split('\'').next()) else { return false };
    if !is_nonce(nonce) {
        return false;
    }
    let Some(dir) = stamp_dir(env) else { return false };
    let file = jspath::join(Style::native(), &[&dir, &format!("{nonce}.json")]);
    let stamp = fs::read(file).ok().and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    stamp.is_some_and(|stamp| stamp["id"] == id && stamp["at"].as_i64().is_some_and(|at| now_ms - at < STAMP_TTL_MS))
}
