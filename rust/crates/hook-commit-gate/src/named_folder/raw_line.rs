//! The raw line read by its blanks alone, whatever quotes, brackets or runners stand in it: it refuses more than it
//! has to and is not led astray by them.

use std::sync::LazyLock;

use regex::Regex;

use super::{is_literal, ACTS, FOLDER_FLAG, REPOSITORY_FLAGS};

const REPOSITORY_VARIABLES: [&str; 2] = ["GIT_DIR", "GIT_WORK_TREE"];
const QUOTES: [char; 3] = ['"', '\'', '`'];
const CLOSERS: [char; 5] = ['"', '\'', '`', ')', '}'];
/// Puts words of its own into the command it is given.
const FILLS_IN: &str = "xargs";

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

fn ends_as_git(word: &str) -> bool {
    let word = word.replace(QUOTES, "").to_lowercase();
    let word = word.strip_suffix(".exe").unwrap_or(&word);
    word.strip_suffix("git").is_some_and(|before| !before.ends_with(|c| is_name(c) || c == '.'))
}

fn is_act(word: &str) -> bool {
    let bare = word.replace([QUOTES[0], QUOTES[1], QUOTES[2], '\\'], "").to_lowercase();
    ACTS.contains(&bare.split(|c| !is_name(c)).next().unwrap_or(""))
}

/// Whether an option or the subcommand of a git may stand at `at`: after the git, an option or the value of one.
fn may_belong(words: &[&str], at: usize) -> bool {
    let is_option = |word: &str| word.trim_start_matches(QUOTES).starts_with('-');
    let before = |back: usize| at.checked_sub(back).map(|at| words[at]);
    before(1).is_some_and(|word| ends_as_git(word) || is_option(word) || word.ends_with(CLOSERS)) || before(2).is_some_and(is_option)
}

fn sets_repository(word: &str, next: Option<&&str>) -> bool {
    let word = word.trim_start_matches(|c: char| !is_name(c)).to_uppercase();
    let name = word.strip_prefix("ENV:").unwrap_or(&word);
    REPOSITORY_VARIABLES.iter().filter_map(|variable| name.strip_prefix(variable)).any(|rest| {
        rest.starts_with(['=', '+']) || rest.is_empty() && next.is_some_and(|next| next.starts_with('='))
    })
}

/// The value `text` starts with: to the next blank outside the quotes it opens.
fn value_of(text: &str) -> &str {
    let text = text.trim_start();
    let mut open = None;
    let end = text.find(|c: char| {
        match open {
            Some(quote) if c == quote => open = None,
            None if c == '"' || c == '\'' => open = Some(c),
            _ => {}
        }
        open.is_none() && c.is_whitespace()
    });
    &text[..end.unwrap_or(text.len())]
}

/// Whether the line adds or commits and names a repository for git by anything but `-C` and a literal path.
pub fn is_unwritten(line: &str) -> bool {
    let line = line.replace("\\\n", " ").replace("`\n", " ");
    let found: Vec<regex::Match> = WORD.find_iter(&line).collect();
    let words: Vec<&str> = found.iter().map(|word| word.as_str()).collect();
    let Some(git) = words.iter().position(|word| ends_as_git(word)) else { return false };
    let Some(act) = (git + 1..words.len()).rev().find(|at| is_act(words[*at]) && may_belong(&words, *at)) else { return false };
    let is_filled_in = words.iter().any(|word| word.contains(FILLS_IN));
    let names_unwritten = |at: usize| {
        let flag = words[at].trim_matches(QUOTES);
        let is_repository = REPOSITORY_FLAGS.iter().any(|name| flag.starts_with(name));
        is_repository || flag == FOLDER_FLAG && (is_filled_in || !is_literal(value_of(&line[found[at].end()..])))
    };
    (0..act).any(|at| sets_repository(words[at], words.get(at + 1))) || (git + 1..act).any(|at| may_belong(&words, at) && names_unwritten(at))
}
