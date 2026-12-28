//! A build that has held its target folder past five minutes while others wait for it is told to its session's coordinator
//! (scripts/broker/long-hold-notice.mjs). The first waiter to see it writes one notice for the hold; a hook delivers it.
//! Nothing is stopped.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime};

use kit_base::jspath::{self, Style};
use kit_broker::slots::build_grant::is_long_hold;
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_broker::slots::wait_reason::same_folder;
use serde_json::Value;

pub const NOTICE_DIR: &str = "long-hold-notices";
const KEPT: Duration = Duration::from_secs(2 * 60 * 60);
const MS_PER_MINUTE: i64 = 60_000;

fn agent_of(writer: &str) -> String {
    writer.split('|').nth(1).filter(|agent| !agent.is_empty()).map_or_else(|| "the main thread".to_string(), |agent| format!("agent {agent}"))
}

fn sweep(folder: &str) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let changed = entry.metadata().and_then(|meta| meta.modified()).ok();
        if changed.and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > KEPT) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Writes the notice when `hold` is past the limit and has none. A failed write never holds up the waiting build.
pub fn report_long_hold(dir: &str, hold: &Value, queue: &[Value], now_ms: i64) {
    let session: String = text(hold, "writer").split('|').next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).collect();
    if session.is_empty() || !is_long_hold(hold, now_ms) {
        return;
    }
    let folder = jspath::join(Style::native(), &[dir, NOTICE_DIR]);
    let base = jspath::join(Style::native(), &[&folder, &format!("{session}--{}", text(hold, "name"))]);
    let pending = format!("{base}.notice");
    if Path::new(&pending).exists() || Path::new(&format!("{base}.told")).exists() {
        return;
    }
    let minutes = date_parse(text(hold, "ts")).map_or(0, |ts| (now_ms - ts) / MS_PER_MINUTE);
    let mut lines = vec![
        format!("A build has held its target folder for {minutes} min, past 5, and other builds wait for it (KIT-T2339)."),
        format!("holder, {} (pid {}): {}", agent_of(text(hold, "writer")), hold["pid"], text(hold, "label")),
        "waiting when this was written:".to_string(),
    ];
    let waiters = queue.iter().filter(|t| same_folder(text(t, "targetDir"), text(hold, "targetDir")));
    lines.extend(waiters.map(|t| format!("  {}: {}", agent_of(text(t, "writer")), text(t, "label"))));
    lines.push("Nothing was stopped, and no run is stopped automatically.\n".to_string());
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    sweep(&folder);
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&pending);
    let _ = made.and_then(|mut file| file.write_all(lines.join("\n").as_bytes()));
}
