//! The build folders the sweep does not touch until the maintainer decides: `build-sweep-holds.txt` in the sweep's home, one
//! `path | reason | date` on a line, `#` before a remark.

use kit_base::Env;
use kit_broker::builds::receipt::sweep_home;

use crate::stat::join;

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

/// The holds of the list; none when there is no list, an error when there is one that cannot be read.
pub fn read_holds(file: &str) -> std::io::Result<Vec<Hold>> {
    let text = match std::fs::read(file) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        read => read?,
    };
    let holds = String::from_utf8_lossy(&text)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('|').map(|field| field.trim().to_string());
            let mut next = || fields.next().unwrap_or_default();
            Hold { dir: next(), reason: next(), date: next() }
        })
        .filter(|hold| !hold.dir.is_empty())
        .collect();
    Ok(holds)
}
