//! The pending alert orient shows each session (hooks/lib/data-sync-alert.mjs): one line per project whose store is not
//! synced, until a sync of it, or for a failed push of the shared repo any project's sync, lands.

use std::fs;
use std::path::{Path, PathBuf};

use kit_base::iso_time::iso_string;
use kit_base::Env;

/// Opens the line of a push that did not land, which concerns every project of the repo.
pub const PUSH_FAILED: &str = "DATA SYNC FAILED";

fn file(env: &Env) -> PathBuf {
    let home = env.non_empty("CLAUDE_KIT_DATA_SYNC_HOME").map_or_else(|| Path::new(&env.home_dir()).join(".claude").join("data-sync"), PathBuf::from);
    home.join("alert.txt")
}

fn mark(project: &str) -> String {
    format!("(project {})", project.replace('\\', "/"))
}

/// The pending lines that are about another project, the push's included.
fn of_others(file: &Path, project: &str) -> Vec<String> {
    let mark = mark(project);
    fs::read_to_string(file).unwrap_or_default().lines().filter(|line| !line.contains(&mark)).map(str::to_string).collect()
}

/// Best effort, as the words left for the next Stop carry the failure too.
pub fn raise(project: &str, text: &str, env: &Env, now_ms: i64) {
    let file = file(env);
    let said = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut lines = of_others(&file, project);
    lines.push(format!("{} {said} {}", iso_string(now_ms), mark(project)));
    if let Some(folder) = file.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let _ = fs::write(file, format!("{}\n", lines.join("\n")));
}

pub fn clear(project: &str, env: &Env) {
    let file = file(env);
    if !file.exists() {
        return;
    }
    let left: Vec<String> = of_others(&file, project).into_iter().filter(|line| !line.contains(PUSH_FAILED)).collect();
    let _ = if left.is_empty() { fs::remove_file(file) } else { fs::write(file, format!("{}\n", left.join("\n"))) };
}
