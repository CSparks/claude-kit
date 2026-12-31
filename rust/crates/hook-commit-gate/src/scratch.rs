//! Whether every commit of a command runs in a repository the command itself makes in a new temp folder. One form is
//! accepted ([`FORM`]) and each of its steps is matched against what that step may hold; any other line is judged in the
//! folder it starts in.

use kit_base::paths::git_root;
use kit_base::Env;
use kit_shell::shell_segments::segments;

/// Told with the refusal of a line that makes a temp folder in another way.
pub const FORM: &str = "\nA commit in a repository made in a new temp folder is let through only as one line of this form: \
T=$(mktemp -d) && cd \"$T\" && git init -q && ... Every step is joined by && and starts with git, echo, printf, mkdir, touch or true, \
written out; no other variable, no backslash, no other folder change, no git option before the subcommand.\n";

pub const MAKER: &str = "mktemp";
const MAKE: &str = "$(mktemp -d)";
const CHAIN: &str = "&&";
const PLAIN_STEPS: [&str; 5] = ["echo", "printf", "mkdir", "touch", "true"];
const GIT_STEPS: [&str; 6] = ["add", "commit", "status", "log", "diff", "show"];
const COMMIT: &str = "commit";
/// The only settings a scratch repository gets: any other could send git, or a later step, elsewhere.
const IDENTITY: &str = "user.";
const INIT_WORDS: [&str; 5] = ["-q", "--quiet", "-b", "main", "master"];
/// Text that could write or run what the steps do not show.
const NEVER: [&str; 6] = ["`", "\\", "\n", "\r", "<(", ">("];
const GIT_FOLDER: &str = ".git";
const GIT_LISTS: [&str; 2] = [".gitignore", ".gitattributes"];
/// A word with one of these may become another word when the shell expands it.
const PATTERNS: [char; 7] = ['*', '?', '[', ']', '{', '}', '~'];

/// The variable of the first step, `NAME=$(mktemp -d)`.
fn made_in(text: &str) -> Option<&str> {
    let name = text.trim().strip_suffix(MAKE)?.strip_suffix('=')?;
    let is_name = name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (is_name && !name.to_ascii_lowercase().starts_with("git_")).then_some(name)
}

/// `text` without its uses of the variable `name`; `None` when it expands anything else.
fn without_variable(text: &str, name: &str) -> Option<String> {
    let mut pieces = text.split('$');
    let mut kept = pieces.next().unwrap_or("").to_string();
    for piece in pieces {
        let braced = piece.strip_prefix(&format!("{{{name}}}"));
        let plain = piece.strip_prefix(name).filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        kept.push_str(braced.or(plain)?);
    }
    Some(kept)
}

fn names_git_folder(text: &str) -> bool {
    let bare = text.replace(['"', '\''], "").to_ascii_lowercase();
    GIT_LISTS.iter().fold(bare, |text, list| text.replace(list, "")).contains(GIT_FOLDER)
}

fn is_init(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words.next() == Some("git") && words.next() == Some("init") && words.all(|word| INIT_WORDS.contains(&word))
}

fn is_step(text: &str) -> bool {
    let mut words = text.split_whitespace();
    match words.next() {
        Some("git") => match words.next() {
            Some("config") => words.next().is_some_and(|key| key.starts_with(IDENTITY)),
            Some(sub) => GIT_STEPS.contains(&sub),
            None => false,
        },
        Some(word) => PLAIN_STEPS.contains(&word) && !text.contains(PATTERNS),
        None => false,
    }
}

/// The folder `mktemp` makes its folders in is inside no repository.
fn temp_is_apart(env: &Env) -> bool {
    let apart = |dir: &str| git_root(dir, env).is_empty();
    apart(&env.temp_dir()) && env.non_empty("TMPDIR").is_none_or(apart)
}

/// `command` is a line of the form [`FORM`] tells, with a commit in it.
pub fn holds_every_commit(command: &str, shell: &str, env: &Env) -> bool {
    if shell != "bash" || !command.contains(MAKER) || NEVER.iter().any(|text| command.contains(text)) {
        return false;
    }
    let read = segments(command, shell);
    let [make, enter, init, steps @ ..] = read.parts.as_slice() else { return false };
    let is_one_chain = read.parts[1..].iter().all(|part| part.after == CHAIN);
    let Some(name) = made_in(&make.text).filter(|_| is_one_chain && !read.ambiguous()) else { return false };
    let steps: Option<Vec<String>> = steps.iter().map(|part| without_variable(&part.text, name)).collect();
    let Some(steps) = steps else { return false };
    let commits = |text: &String| text.split_whitespace().take(2).eq(["git", COMMIT]);
    enter.text.trim() == format!("cd \"${name}\"")
        && is_init(&init.text)
        && steps.iter().all(|text| is_step(text) && !names_git_folder(text))
        && steps.iter().any(commits)
        && temp_is_apart(env)
}

#[cfg(test)]
mod tests;
