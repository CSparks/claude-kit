//! The machine-local log of maintenance gaps a hook noticed but could not fix (hooks/lib/maintenance-log.mjs).

use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::js;

pub fn maint_log(env: &Env) -> String {
    jspath::join(Style::native(), &[&env.home_dir(), ".claude", "maintenance-gaps.log"])
}

/// Appends a gap once: the (kind, file, detail) triple is the key, the timestamp is not. Never fails.
pub fn log_gap(env: &Env, kind: &str, file: &str, detail: &str, now_ms: i64) {
    let row = format!("{kind}\t{file}\t{detail}");
    let log = maint_log(env);
    let existing = match std::fs::read(&log) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return,
    };
    if existing.split('\n').any(|line| line.ends_with(&row)) {
        return;
    }
    let line = format!("{}\t{row}\n", js::iso_string(now_ms));
    let _ = std::fs::OpenOptions::new().append(true).create(true).open(&log).and_then(|mut f| f.write_all(line.as_bytes()));
}
