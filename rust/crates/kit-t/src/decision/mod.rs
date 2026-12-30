//! The decisions of a store: recorded from a draft, revised, and the tickets they sign.

mod amends;
mod decide;
mod labels;
mod mirror;
mod quotes;
mod related;
mod revise;
mod sign;
mod support;
mod words;

use kit_base::jspath::{self, Style};
use kit_store::tickets::frontmatter::{comment_of, frontmatter_block};

pub use decide::decide;
pub use quotes::rejected_answer_problem;
pub use revise::revise;
pub use sign::sign;

const STORE: &str = "decisions";
const DAY_LETTERS: usize = 10;

fn folder(root: &str) -> String {
    jspath::join(Style::native(), &[root, ".ai", STORE])
}

/// The file names of a folder in order. The error is worded as Node's.
fn names(folder: &str) -> Result<Vec<String>, String> {
    let entries = kit_base::local_files::entries(folder).map_err(|why| kit_store::command::file_error(&why, "scandir", folder))?;
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    Ok(names)
}

/// Whether a file of the store holds the decision `id`.
fn is_named(file: &str, id: &str) -> bool {
    file.strip_prefix(id).is_some_and(|rest| rest == ".md" || rest.starts_with('-'))
}

fn is_date(text: &str) -> bool {
    crate::pattern::pattern!(r"^\d{4}-\d{2}-\d{2}$").is_match(text)
}

/// The body of a draft: what follows its first line end, without space at its end.
fn body_of(text: &str) -> &str {
    let text = text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')).unwrap_or(text);
    text.trim_end_matches(kit_base::jstext::is_space)
}

/// A line for each value of a draft whose end is taken for a comment and left out.
fn cut(verb: &str, draft: &str) -> Vec<String> {
    let front = frontmatter_block(draft);
    let line = |key: &str| {
        let cut = comment_of(front, key)?;
        Some(format!("{verb}: the {key} ends before \"{cut}\", for a # after a space starts a comment. To keep it, write the {key} in quotes ({key}: \"…\")."))
    };
    ["title", "summary", "source", "no_work"].into_iter().filter_map(line).collect()
}

fn today(now_ms: i64) -> String {
    kit_store::js::iso_string(now_ms).chars().take(DAY_LETTERS).collect()
}
