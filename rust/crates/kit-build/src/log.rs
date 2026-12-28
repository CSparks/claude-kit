//! What the build log is told of a build. A log that cannot be written is said once on the error stream and changes nothing
//! else.

use std::sync::atomic::{AtomicBool, Ordering};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::slots::build_log::append;
use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Value};

use crate::machine::now_ms;

const COMMAND_CHARS: usize = 300;

/// Appends one line; the first that fails is reported.
pub fn write(env: &Env, record: Value) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let Value::Object(record) = record else { return };
    if let Err(error) = append(env, now_ms(), record) {
        if !SAID.swap(true, Ordering::Relaxed) {
            eprintln!("[build-log] this build is not in the build log, and goes on: {error}");
        }
    }
}

/// The cargo command as records and log lines name it: no program path and no folder.
pub fn command_text(args: &[String]) -> String {
    format!("cargo {}", args.join(" ")).chars().take(COMMAND_CHARS).collect()
}

/// A call given to the Node runner.
pub fn handed_over(env: &Env, cwd: &str, args: &[String], why: &str) {
    let record = json!({
        "kind": "build",
        "event": "handed-over",
        "id": format!("{}-{}", now_ms(), std::process::id()),
        "ts": iso_string(now_ms()),
        "runner": "node",
        "project": jspath::basename(Style::native(), cwd),
        "cwd": cwd,
        "command": command_text(args),
        "why": why,
    });
    write(env, record);
}
