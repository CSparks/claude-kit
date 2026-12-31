//! Writing the records of the build slot folder. Each is written whole beside its place and renamed into it, so no reader,
//! Node's included, sees half of one. Node's readers delete a ticket they cannot parse.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use serde_json::Value;

const TRIES: usize = 5;
const PAUSE: Duration = Duration::from_millis(20);
const TICKET_WIDTH: usize = 15;

fn tried(mut act: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..TRIES {
        if act().is_ok() {
            return Ok(());
        }
        thread::sleep(PAUSE);
    }
    act()
}

/// Deletes a record. Windows refuses that for a file another process is deleting or holds open, so it is tried again.
/// True once the file is gone.
pub fn discard(path: &str) -> bool {
    tried(|| match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    })
    .is_ok()
}

/// The folder of the slot folder where half-written files stand. A new file in the slot folder itself takes several times
/// as long, that near to the Claude home (KIT-T2599).
const WRITING: &str = "writing";

/// Puts `record` at `path`, under the slot folder `dir`.
pub fn write_record(dir: &str, path: &str, record: &Value) -> io::Result<()> {
    let writing = jspath::join(Style::native(), &[dir, WRITING]);
    let beside = jspath::join(Style::native(), &[&writing, &format!("tmp-{}-{}", std::process::id(), jspath::basename(Style::native(), path))]);
    std::fs::create_dir_all(&writing)?;
    std::fs::write(&beside, jstext::to_json(record))?;
    tried(|| std::fs::rename(&beside, path)).inspect_err(|_| {
        discard(&beside);
    })
}

/// Replaces a live record. One that was deleted stays deleted. True when the new record is in place.
pub fn rewrite_record(dir: &str, path: &str, record: &Value) -> bool {
    Path::new(path).exists() && write_record(dir, path, record).is_ok()
}

/// The name of a ticket taken at `now_ms`: names sort by arrival, and no two are alike.
pub fn ticket_name(now_ms: i64) -> String {
    static TAKEN: AtomicU32 = AtomicU32::new(0);
    format!("{now_ms:0TICKET_WIDTH$}-{}-r{}", std::process::id(), TAKEN.fetch_add(1, Ordering::Relaxed))
}
