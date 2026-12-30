//! `--clean-room`: a search that leaves out the files a project declares closed, `closed_paths` in its `.ai/config.yml`
//! (scripts/q-closed.mjs). Paths are compared absolute and resolved.

use std::rc::Rc;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_store::config::closed_paths;
use kit_store::exclusions::glob_to_regexp;
use regex::Regex;

use crate::ctx::{dirname, join, Ctx};
use crate::filter::is_glob;
use crate::row::Row;

/// What one entry of the list closes: the path it names and everything under it.
enum Closed {
    Path(String),
    Glob(Option<Regex>),
}

impl Closed {
    fn closes(&self, path: &str) -> bool {
        let mut at = path;
        while !at.is_empty() {
            let is_closed = match self {
                Closed::Path(closed) => at == closed,
                Closed::Glob(pattern) => pattern.as_ref().is_some_and(|pattern| pattern.is_match(at.strip_prefix('/').unwrap_or(at))),
            };
            if is_closed {
                return true;
            }
            at = at.rfind('/').map_or("", |slash| &at[..slash]);
        }
        false
    }
}

pub struct Room {
    tests: Vec<Closed>,
    names: String,
    ctx: Rc<Ctx>,
}

/// The path with its existing part resolved, case-folded where the disk ignores case.
fn canonical(ctx: &Ctx, path: &str) -> String {
    let mut at = ctx.resolve(path);
    let mut tail: Vec<String> = Vec::new();
    let full = loop {
        let whole = |at: &str| join(&std::iter::once(at).chain(tail.iter().rev().map(String::as_str)).collect::<Vec<_>>());
        if let Some(real) = local_files::real(&at) {
            break whole(&real);
        }
        let parent = dirname(&at);
        if parent == at {
            break whole(&at);
        }
        tail.push(jspath::basename(Style::native(), &at).to_string());
        at = parent;
    };
    let slashed = jspath::slashed(&full).trim_end_matches('/').to_string();
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

fn distinct<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    names.fold(Vec::new(), |mut all, name| {
        if !all.contains(&name) {
            all.push(name);
        }
        all
    })
}

impl Room {
    /// The room for a search over `roots`, whose lists add up; a refusal when none of them has one.
    pub fn open(ctx: &Rc<Ctx>, roots: &[&str]) -> Result<Room, Row> {
        let declared: Vec<(String, String)> = distinct(roots.iter().copied().filter(|root| !root.is_empty()))
            .into_iter()
            .flat_map(|root| closed_paths(root).into_iter().map(|entry| (entry, root.to_string())))
            .collect();
        if declared.is_empty() {
            return Err(Row::stopped("clean room: refused. This project declares no closed_paths in .ai/config.yml, so nothing was searched."));
        }
        let test = |(entry, root): &(String, String)| {
            let path = canonical(ctx, &ctx.resolve_in(&canonical(ctx, root), entry));
            if is_glob(&path) { Closed::Glob(glob_to_regexp(&path)) } else { Closed::Path(path) }
        };
        let names = distinct(declared.iter().map(|(entry, _)| entry.as_str())).join(", ");
        Ok(Room { tests: declared.iter().map(test).collect(), names, ctx: Rc::clone(ctx) })
    }

    pub fn closes(&self, path: &str) -> bool {
        let path = canonical(&self.ctx, path);
        self.tests.iter().any(|test| test.closes(&path))
    }

    /// The refusal when a path that was asked for is closed.
    pub fn refuse(&self, paths: &[String]) -> Option<Row> {
        let text = || format!("clean room: refused. That target is in closed_paths ({}); nothing was read back.", self.names);
        paths.iter().any(|path| self.closes(path)).then(|| Row::stopped(text()))
    }

    /// What every answer from the room ends with.
    pub fn note(&self) -> Row {
        Row::note(format!("clean room: closed paths left out of this answer ({}), so no hit is no proof they hold none.", self.names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_closes_what_is_under_it() {
        let path = Closed::Path("d:/r/secret".into());
        assert!(path.closes("d:/r/secret/a/b") && path.closes("d:/r/secret") && !path.closes("d:/r/secrets/a"));
        let glob = Closed::Glob(glob_to_regexp("d:/r/**/*.key"));
        assert!(glob.closes("d:/r/a/b.key/c") && !glob.closes("d:/r/a/b"));
    }
}
