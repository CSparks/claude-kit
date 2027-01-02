//! `kit-q`: the search command of the kit. It answers the verbs about code and text named in [`entry::ANSWERED`] and those
//! about work items in [`work`], and gives every other call to `scripts/q.mjs` of the same kit folder, whose output it
//! leaves untouched.
//!
//! One run answers one call: nothing stays resident, and the index of a repo is a database file two runs may share.

pub mod answer;
pub mod closed;
pub mod code_root;
pub mod ctx;
pub mod decision_links;
pub mod entry;
pub mod filter;
pub mod flags;
pub mod fts;
pub mod fts_words;
pub mod gap_hints;
pub mod gates;
pub mod hints;
pub mod index;
pub mod item_file;
pub mod js_pattern;
pub mod limits;
pub mod lines;
pub mod matching;
pub mod multiline;
pub mod pattern;
pub mod prefilter;
pub mod project;
pub mod records;
pub mod registry;
pub mod render;
pub mod rev;
pub mod rev_git;
pub mod row;
pub mod rules;
pub mod scan_dir;
pub mod show;
pub mod target;
pub mod text;
pub mod value;
pub mod verbs;
pub mod work;

pub(crate) use kit_store::unserved;

/// Why a call has no rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The error text the command ends with.
    Message(String),
    /// A refusal, printed as it stands.
    Refused(String),
    /// Something this program does not do yet; `q.mjs` answers.
    HandOver,
}

impl Stop {
    pub fn message(text: impl std::fmt::Display) -> Stop {
        Stop::Message(text.to_string())
    }
}

pub type Rows = Result<Vec<row::Row>, Stop>;
