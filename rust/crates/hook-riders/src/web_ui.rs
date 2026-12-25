//! The files of the kit web UI under `<claude home>/claude-kit-web` that hooks read and write (hooks/lib/web-ui.mjs).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kit_base::Env;
use kit_broker::lock::{pid_alive, read_lock};
use kit_store::subagent_transcript::claude_home;
use serde_json::Value;

const ADDRESS_TOLD: &str = "address-told";

pub fn web_dir(env: &Env) -> PathBuf {
    Path::new(&claude_home(env).home).join("claude-kit-web")
}

/// The server's lease while its process exists.
pub fn live_lease(dir: &Path) -> Option<Value> {
    let lease = read_lock(dir.join("server.json").to_str()?)?;
    let number = |key: &str| lease.get(key).and_then(Value::as_i64);
    let alive = number("port").is_some() && number("pid").is_some_and(pid_alive);
    alive.then_some(lease)
}

pub fn address_told(dir: &Path) -> bool {
    dir.join(ADDRESS_TOLD).exists()
}

pub fn mark_address_told(dir: &Path, at: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(ADDRESS_TOLD), at)
}
