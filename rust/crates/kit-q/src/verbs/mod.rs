//! The three searches over an index: `code` for text, `sym` for definitions and uses, `file` for paths.

mod code;
mod file;
mod named;
mod sym;

pub use named::definitions_named;

use kit_store::tickets::js_text::locale_compare;

use crate::ctx::Ctx;
use crate::flags::Flags;
use crate::index::{Indexes, Source};
use crate::row::Row;
use crate::Rows;

const DEFAULT_KINDS: [&str; 3] = ["code", "doc", "config"];
const TICKET: &str = "ticket";

/// One search: what it looks for and where.
pub struct Search<'a> {
    pub ctx: &'a Ctx,
    pub indexes: &'a Indexes,
    pub root: &'a str,
    pub source: &'a Source,
    pub text: &'a str,
    pub flags: &'a Flags,
}

/// The kinds a search covers when `--kind` names none.
fn default_kinds() -> Vec<String> {
    DEFAULT_KINDS.iter().map(|kind| kind.to_string()).collect()
}

/// The order of `localeCompare`, exact where the shared ordering knows both texts to be plain.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    locale_compare(a, b)
}

pub fn rows(verb: &str, search: &Search) -> Rows {
    match verb {
        "code" if search.text.is_empty() => {
            Ok(vec![Row::note("usage: q code <text> [--regex] [--multiline] [-i] [-w] [--lang L] [--path P] [--not-path G] [-C n]")])
        }
        "code" => code::rows(search),
        "sym" => sym::rows(search),
        _ if search.text.is_empty() => Ok(vec![Row::note("usage: q file <substring|glob>")]),
        _ => file::rows(search),
    }
}
