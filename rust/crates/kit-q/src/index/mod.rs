//! The searchable index of a repo and the frameworks it holds (scripts/code-index.mjs): the text of each file in a trigram
//! table, and its symbols. The files are shared with the JavaScript, schema and stamps included.
//!
//! A refresh asks git what changed and reads only those files again. A temporary folder has no index: its files are listed
//! and read.

pub mod extract;
pub mod git;
pub mod parallel;
pub mod roots;
pub mod source;
mod states;
mod store;
mod sweep;
pub mod texts;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use rusqlite::Connection;

use crate::ctx::Ctx;
use crate::Stop;
use source::File;

const FORCE_SCAN_ENV: &str = "CLAUDE_KIT_CODE_INDEX_FORCE_SCAN";

/// The files a search covers, level with the tree.
#[derive(Default)]
pub struct Index {
    /// `None` when the files are read off the disk instead.
    pub db: Option<Connection>,
    pub files: Vec<File>,
    /// Another run was writing the index, so it is as that run last left it.
    pub busy: bool,
}

/// Where a search takes its files from.
#[derive(Clone)]
pub enum Source {
    /// The index of the repo that is searched.
    Repo,
    Listed(Rc<Index>),
}

/// The indexes this run has brought level, by their repo.
#[derive(Default)]
pub struct Indexes {
    fresh: RefCell<HashMap<(String, bool), Rc<Index>>>,
}

pub fn database_path(ctx: &Ctx, root: &str) -> String {
    crate::ctx::join(&[&roots::cache_dir(&ctx.env), &format!("{}.db", roots::index_key(root))])
}

impl Indexes {
    /// The index `source` names for `root`. Without `tickets` the work-store items are not looked at again.
    pub fn of(&self, ctx: &Ctx, source: &Source, root: &str, tickets: bool) -> Result<Rc<Index>, Stop> {
        if let Source::Listed(index) = source {
            return Ok(Rc::clone(index));
        }
        let known = |tickets: bool| self.fresh.borrow().get(&(root.to_string(), tickets)).cloned();
        if let Some(index) = known(true).or_else(|| known(tickets)) {
            return Ok(index);
        }
        let index = Rc::new(refresh(ctx, root, tickets)?);
        self.fresh.borrow_mut().insert((root.to_string(), tickets), Rc::clone(&index));
        Ok(index)
    }
}

fn refresh(ctx: &Ctx, root: &str, tickets: bool) -> Result<Index, Stop> {
    let roots = source::roots(ctx, root);
    let scan_only = ctx.env.non_empty(FORCE_SCAN_ENV).is_some() || (!roots::has_own_cache_dir(&ctx.env) && roots::is_temporary(root, &ctx.env));
    if scan_only {
        return Ok(Index { files: source::list(root, &roots, &ctx.env), ..Index::default() });
    }
    sweep::start_when_due(ctx);
    store::refresh(&database_path(ctx, root), root, &roots, tickets, &ctx.env).map_err(Stop::message)
}
