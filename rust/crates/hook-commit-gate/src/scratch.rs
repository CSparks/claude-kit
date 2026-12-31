//! Whether every commit of a command runs in a folder the command itself makes with `mktemp -d`, outside every
//! repository. Only a line that leaves no other reading says yes: any word that could lead the shell or git elsewhere
//! leaves the commit to be judged in the folder the line starts in.

use kit_base::paths::git_root;
use kit_base::Env;
use kit_shell::hits::git_calls::{commit_calls, GitCall};
use kit_shell::shell_cwd::is_plain_line;
use kit_shell::shell_segments::{segments, Segment};
use kit_shell::temp_variables::may_rebind;

const MAKE: &str = "$(mktemp -d)";
const MAKER: &str = "mktemp";
const MOVES: [&str; 4] = ["cd", "chdir", "pushd", "popd"];
const CHAIN: &str = "&&";
/// Text, in lower case, that can send git, `mktemp` or a folder of the line to another place.
const LEADS_AWAY: [&str; 14] = [
    "git_", "git-dir", "gitdir", "work-tree", "worktree", "tmpdir", "temp=", "tmp=", "path=", "()", "alias", "mklink", "junction", "symlink",
];
const LINKER: &str = "ln";

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
}

fn count(text: &str, wanted: &str) -> usize {
    words(text).filter(|word| *word == wanted).count()
}

/// The words that change folder, however they are quoted.
fn moves_in(text: &str) -> usize {
    let bare = text.replace(['"', '\'', '\\'], "");
    words(&bare).filter(|word| MOVES.iter().any(|name| word.eq_ignore_ascii_case(name))).count()
}

/// The variable of `NAME=$(mktemp -d)`.
fn made_in(text: &str) -> Option<&str> {
    let (name, value) = text.trim().split_once('=')?;
    let value = value.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(value);
    let is_name = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (is_name && value == MAKE).then_some(name)
}

/// What a `cd` with one word names, one pair of double quotes dropped.
fn target(text: &str) -> Option<&str> {
    let word = text.trim().strip_prefix("cd ")?.trim();
    let word = word.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(word);
    (!word.is_empty() && !word.contains(char::is_whitespace)).then_some(word)
}

fn is_variable(word: &str, name: &str) -> bool {
    word == format!("${name}") || word == format!("${{{name}}}")
}

/// A folder below the one the shell is in, written out.
fn is_below(word: &str) -> bool {
    let is_name = |part: &str| !part.is_empty() && part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || "_.@+-".contains(c));
    !word.starts_with('-') && word.split('/').all(is_name)
}

/// The step at `at` surely runs before the one at `last`: it opens its chain, or everything up to `last` hangs on it.
fn is_sure(parts: &[Segment], at: usize, last: usize) -> bool {
    parts[at].after != CHAIN || parts[at + 1..=last].iter().all(|part| part.after == CHAIN)
}

/// The folder `mktemp` makes its folders in is inside no repository, and its name is one word.
fn temp_is_apart(env: &Env) -> bool {
    let apart = |dir: &str| !dir.contains(char::is_whitespace) && git_root(dir, env).is_empty();
    git_root(&env.temp_dir(), env).is_empty() && env.non_empty("TMPDIR").is_none_or(apart)
}

/// The commits of a step that is itself a plain `git commit` in the folder the shell is in, or `None`.
fn commits_here(text: &str, shell: &str, env: &Env) -> Option<usize> {
    let found = commit_calls(text, shell, "", env);
    let is_here = |call: &GitCall| text.trim().starts_with("git ") && !(call.unparsed || call.explicit_dir || call.is_elsewhere);
    match found.as_slice() {
        [] => Some(0),
        [call] if is_here(call) => Some(1),
        _ => None,
    }
}

/// Every commit of `command`, one or more, runs in a folder of its own making.
pub fn holds_every_commit(command: &str, shell: &str, env: &Env) -> bool {
    let lower = command.to_ascii_lowercase();
    let is_open = shell != "bash" || LEADS_AWAY.iter().any(|text| lower.contains(text)) || count(&lower, LINKER) > 0;
    if count(command, MAKER) != 1 || is_open || may_rebind(command) || !is_plain_line(command, shell) {
        return false;
    }
    let read = segments(command, shell);
    let parts = &read.parts;
    if read.ambiguous() {
        return false;
    }
    let Some((made, name)) = parts.iter().enumerate().find_map(|(at, part)| Some((at, made_in(&part.text)?))) else { return false };
    let Some(entered) = (made + 1..parts.len()).find(|at| target(&parts[*at].text).is_some_and(|word| is_variable(word, name))) else { return false };
    // Named once to be set, and by the `cd`: any other use before the move could change it or remove the folder.
    let named: usize = parts[..=entered].iter().map(|part| count(&part.text, name)).sum();
    let used: usize = [format!("${name}"), format!("${{{name}}}")].iter().map(|used| command.matches(used.as_str()).count()).sum();
    if named != 2 || count(command, name) != used + 1 {
        return false;
    }
    let commits: Option<Vec<usize>> = parts.iter().map(|part| commits_here(&part.text, shell, env)).collect();
    let Some(commits) = commits.filter(|each| each[..=entered].iter().all(|found| *found == 0)) else { return false };
    let Some(last) = commits.iter().rposition(|found| *found > 0) else { return false };
    let is_entered = is_sure(parts, made, last) && (entered == made + 1 || is_sure(parts, entered, last));
    let stays = |part: &Segment| match moves_in(&part.text) {
        0 => true,
        1 => target(&part.text).is_some_and(|word| is_variable(word, name) || is_below(word)),
        _ => false,
    };
    is_entered && parts[entered + 1..].iter().all(stays) && temp_is_apart(env)
}

#[cfg(test)]
mod tests;
