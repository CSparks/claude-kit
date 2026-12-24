//! Finding a detached run's record (`locateRun` of scripts/broker/detached-run.mjs, all a hook reaches). Starting,
//! waiting for and describing a run is the `builds` command and stays JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

use crate::slots::git::git;

use super::inside::inside;

static SPACE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\s+").ok());

pub fn runs_dir(root: &str) -> String {
    jspath::join(Style::native(), &[root, "target", "broker", "runs"])
}

pub fn read_run(root: &str, id: &str) -> Option<Value> {
    let path = jspath::join(Style::native(), &[&runs_dir(root), &format!("{id}.json")]);
    serde_json::from_str::<Value>(&String::from_utf8_lossy(&std::fs::read(path).ok()?)).ok().filter(|v| !v.is_null())
}

fn said(cwd: &str, args: &[&str], env: &Env) -> Option<String> {
    let ran = git(args, cwd, env);
    (ran.code == 0).then_some(ran.out)
}

/// The folder of a `.gitmodules` path, None for one that is not a plain path under `root`: absolute, a drive, a network
/// path or one that climbs (`differences.json`).
fn submodule_dir(cwd: &str, root: &str, sub: &str) -> Option<String> {
    let rooted = sub.starts_with(['/', '\\']) || sub.as_bytes().get(1) == Some(&b':');
    let climbs = sub.split(['/', '\\']).any(|part| part == "..");
    (!rooted && !climbs).then(|| jspath::resolve(Style::native(), cwd, &[root, sub]))
}

/// The checkouts a run started from `cwd`'s tree may have recorded in: its own root, the superprojects above it and the
/// submodules of each.
fn run_roots(cwd: &str, env: &Env) -> Vec<String> {
    let own = said(cwd, &["rev-parse", "--show-toplevel"], env).unwrap_or_else(|| cwd.to_string());
    let mut roots = vec![own.clone()];
    let mut up = said(&own, &["rev-parse", "--show-superproject-working-tree"], env).unwrap_or_default();
    while !up.is_empty() && !roots.contains(&up) {
        roots.push(up.clone());
        up = said(&up, &["rev-parse", "--show-superproject-working-tree"], env).unwrap_or_default();
    }
    for root in roots.clone() {
        let listed = said(&root, &["config", "-f", ".gitmodules", "--get-regexp", "^submodule\\..*\\.path$"], env).unwrap_or_default();
        let Some(space) = SPACE.as_ref() else { break };
        for line in listed.split('\n') {
            let Some(sub) = space.split(line.trim()).nth(1).filter(|sub| !sub.is_empty()) else { continue };
            let Some(resolved) = submodule_dir(cwd, &root, sub) else { continue };
            // A link inside the path must not lead out of the checkout (`differences.json`).
            let held = jspath::realpath(&root).zip(jspath::realpath(&resolved)).is_some_and(|(base, real)| inside(&base, &real));
            if held && !roots.contains(&resolved) {
                roots.push(resolved);
            }
        }
    }
    roots
}

/// The record of run `id` and the roots searched: the caller's checkout first.
pub fn locate_run(cwd: &str, id: &str, env: &Env) -> (Option<Value>, Vec<String>) {
    let roots = run_roots(cwd, env);
    let record = roots.iter().find_map(|root| read_run(root, id));
    (record, roots)
}

#[cfg(test)]
#[path = "detached_run_tests.rs"]
mod tests;
