//! The build folders the sweep does not touch until the maintainer decides: `build-sweep-holds.txt` in the sweep's home, one
//! `path | reason | date` on a line, `#` before a remark.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::builds::receipt::sweep_home;

use crate::stat::{beneath, join};

const FILE: &str = "build-sweep-holds.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hold {
    pub dir: String,
    pub reason: String,
    pub date: String,
}

pub fn holds_path(env: &Env) -> String {
    join(&sweep_home(env), FILE)
}

pub fn read_holds(file: &str) -> Vec<Hold> {
    let text = std::fs::read(file).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('|').map(|field| field.trim().to_string());
            let mut next = || fields.next().unwrap_or_default();
            Hold { dir: next(), reason: next(), date: next() }
        })
        .filter(|hold| !hold.dir.is_empty())
        .collect()
}

fn key(cwd: &str, path: &str) -> String {
    let full = jspath::resolve(Style::native(), cwd, &[path]);
    if cfg!(windows) { full.to_lowercase() } else { full }
}

/// The hold that covers `dir`: on the folder itself or on one above it.
pub fn held_by(cwd: &str, dir: &str, holds: &[Hold]) -> Option<Hold> {
    let own = key(cwd, dir);
    holds.iter().find(|hold| {
        let held = key(cwd, &hold.dir);
        own == held || own.starts_with(&beneath(&held))
    }).cloned()
}
