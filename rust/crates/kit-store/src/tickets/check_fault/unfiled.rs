//! The tickets the filer has not come through: one file per shape in `<CLAUDE_HOME>/claude-kit-unfiled`, written before
//! the filer starts and removed when its ticket is filed. `<shape>.json` waits for a filing; `<shape>.<pid>.running` is
//! claimed by the process that files it, and by another one once it is older than any filing.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::Value;

use super::{kit_home, safe_name};

const DIR: &str = "claude-kit-unfiled";
/// How many waiting tickets one filing takes along.
const TAKEN: usize = 4;
const WAITING: &str = "json";
const RUNNING: &str = "running";
/// A claim this old is of a process that ended.
const ABANDONED: Duration = Duration::from_secs(60);

pub(super) struct Claim {
    pub ticket: Value,
    file: PathBuf,
    waiting: PathBuf,
}

fn dir(env: &Env) -> PathBuf {
    PathBuf::from(jspath::join(Style::native(), &[&kit_home(env), DIR]))
}

fn name_of(ticket: &Value) -> String {
    safe_name(ticket.get("shape").and_then(Value::as_str).unwrap_or("ticket"))
}

fn paths(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    (dir.join(format!("{name}.{}.{RUNNING}", std::process::id())), dir.join(format!("{name}.{WAITING}")))
}

fn touch(file: &Path) {
    let _ = fs::File::options().append(true).open(file).and_then(|file| file.set_modified(SystemTime::now()));
}

/// Keeps the caller's `ticket`. A folder that cannot be written leaves it to this filing alone.
pub(super) fn keep(env: &Env, ticket: &Value) -> Claim {
    let dir = dir(env);
    let (file, waiting) = paths(&dir, &name_of(ticket));
    // A gate's dry run files nothing, so it keeps nothing either.
    if !is_gate_dry_run(env) {
        let _ = fs::create_dir_all(&dir).and_then(|()| fs::write(&file, jstext::to_json(ticket)));
        let _ = fs::remove_file(&waiting);
    }
    Claim { ticket: ticket.clone(), file, waiting }
}

/// Claims the tickets that have waited longest, none of the `own` ones.
pub(super) fn earlier(env: &Env, own: &[Claim]) -> Vec<Claim> {
    let dir = dir(env);
    let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
    if is_gate_dry_run(env) {
        return Vec::new();
    }
    let mut waiting: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .filter(|(modified, path)| match path.extension().and_then(|e| e.to_str()) {
            Some(WAITING) => true,
            Some(RUNNING) => modified.elapsed().is_ok_and(|age| age > ABANDONED),
            _ => false,
        })
        .collect();
    waiting.sort();
    let claim = |(_, path): (SystemTime, PathBuf)| {
        let stem = path.file_name()?.to_str()?.split('.').next()?.to_string();
        let (file, waiting) = paths(&dir, &stem);
        if own.iter().any(|claim| claim.waiting == waiting) {
            return None;
        }
        // The rename is the claim: of two processes one gets it.
        fs::rename(&path, &file).ok()?;
        touch(&file);
        let ticket = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
        Some(Claim { ticket, file, waiting })
    };
    waiting.into_iter().filter_map(claim).take(TAKEN).collect()
}

/// `ids` are what the filer answered, in the claims' order. A claim with a ticket number is done with; the others wait
/// again, the one the filer stopped at behind the rest.
pub(super) fn settle(claims: &[&Claim], ids: &[String]) {
    for (at, claim) in claims.iter().enumerate() {
        if ids.get(at).is_some_and(|id| !id.is_empty()) {
            let _ = fs::remove_file(&claim.file);
            continue;
        }
        if at == ids.len() {
            touch(&claim.file);
        }
        let _ = fs::rename(&claim.file, &claim.waiting);
    }
}
