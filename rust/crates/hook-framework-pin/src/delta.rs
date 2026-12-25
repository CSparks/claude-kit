//! What a pin move to origin/main would bring in (framework-pin/delta.mjs): the commit subjects, the crates they
//! change and the consumer's crates that depend on those. A "may break" crate is a candidate: a build decides.

use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::builds::pin_scope::{changed_crates, submodule_crates};
use kit_broker::cargo_lock::{dependents_of, read_lock};

pub const MAX_SUBJECTS: usize = 8;

#[derive(Default)]
pub struct Delta {
    pub subjects: Vec<String>,
    pub more: usize,
    pub files: Vec<String>,
    pub crates: Vec<String>,
    pub may_break: Vec<String>,
    /// A changed file no crate owns, outside docs.
    pub wide: bool,
}

pub fn pin_delta(root: &str, sub: &str, gitlink: &str, origin: &str, env: &Env) -> Delta {
    let run = |args: &[&str]| git(&[&["--no-optional-locks", "-C", sub], args].concat(), root, env);
    let log = run(&["log", "--oneline", &format!("{gitlink}..{origin}")]);
    let all: Vec<&str> = log.split('\n').filter(|l| !l.is_empty()).collect();
    let changed = run(&["diff", "--name-only", "-z", gitlink, origin]);
    let mut out = Delta {
        subjects: all.iter().take(MAX_SUBJECTS).map(|s| s.to_string()).collect(),
        more: all.len().saturating_sub(MAX_SUBJECTS),
        files: changed.split('\0').filter(|f| !f.is_empty()).map(str::to_string).collect(),
        ..Delta::default()
    };
    if out.files.is_empty() {
        return out;
    }
    let files: Vec<&str> = out.files.iter().map(String::as_str).collect();
    let touched = changed_crates(sub, &[origin, gitlink], &files, env);
    // A lock that cannot be read costs the crate lines, never the report.
    let Ok(lock) = read_lock(&jspath::join(Style::native(), &[root, "Cargo.lock"])) else { return out };
    out.wide = !touched.unmapped.is_empty();
    out.crates = touched.crates;
    out.crates.sort();
    if let Some(lock) = lock {
        let framework = submodule_crates(sub, origin, env);
        let in_lock: Vec<&String> = out.crates.iter().filter(|c| lock.has(c)).collect();
        out.may_break = dependents_of(&lock, &in_lock)
            .into_iter()
            .filter(|n| lock.get(n).is_some_and(|p| p.local) && !framework.contains(n))
            .collect();
        out.may_break.sort();
    }
    out
}
