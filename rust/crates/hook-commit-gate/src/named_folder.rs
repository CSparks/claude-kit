//! The folders a git call's `-C` options lead to. One that is not written out is known only to the shell, so the call is
//! judged in the folder the line stands in there.

use std::borrow::Cow;
use std::sync::LazyLock;

use kit_base::jspath::{resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::paths::git_root;
use kit_base::Env;
use kit_shell::git_subcommand::GitOption;
use regex::{Captures, Regex};

const FOLDER_FLAG: &str = "-C";
/// Characters the shell may read as more than themselves.
const EXPANDS: [char; 6] = ['$', '`', '*', '?', '[', '{'];
/// These do so only where the word begins.
const OPENS: [char; 3] = ['~', '(', '@'];
/// Stands for a command that prints the folder: one word that is not written out.
const PRINTED: &str = "$_";

static PRINTED_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(\s-C\s+["']?)(\$\([^()]*\)|`[^`]*`)"#).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

fn is_written_out(folder: &str) -> bool {
    !folder.contains(EXPANDS) && !folder.starts_with(OPENS)
}

/// `command` with each `-C $(...)` as one word: the words of the command inside would read as git's own. One that may
/// itself add or commit stays as it is.
pub fn with_printed_folders_whole(command: &str) -> Cow<'_, str> {
    PRINTED_FOLDER.replace_all(command, |found: &Captures| {
        let acts = ["commit", "add", "stage"].iter().any(|word| found[2].contains(word));
        if acts { found[0].to_string() } else { format!("{}{PRINTED}", &found[1]) }
    })
}

/// Where a git call with these `options`, typed in `from`, acts. For a folder that is not written out that is `from` and
/// the top of its repository: a path typed after it may start at either.
pub fn acts_in(options: &[GitOption], from: &str, env: &Env) -> Vec<String> {
    let named = || options.iter().filter(|option| option.flag == FOLDER_FLAG).map(|option| option.value.as_str());
    if named().all(is_written_out) {
        let enter = |dir: String, folder: &str| resolve(Style::native(), &dir, &[&msys_to_native(folder, env.is_windows(), &env.temp_dir())]);
        return vec![named().fold(from.to_string(), enter)];
    }
    let top = git_root(from, env);
    let mut folders = vec![from.to_string()];
    if !top.is_empty() && resolve(Style::native(), &top, &[]) != resolve(Style::native(), from, &[]) {
        folders.push(top);
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_printed_folder_is_made_one_word() {
        let whole = |command: &str| with_printed_folders_whole(command).into_owned();
        assert_eq!(whole("git -C $(git rev-parse --show-toplevel)/a commit"), "git -C $_/a commit");
        assert_eq!(whole("git -C \"`pwd`\" commit -m \"$(date)\""), "git -C \"$_\" commit -m \"$(date)\"");
        for as_typed in ["git -C a commit -m \"$(date)\"", "git -C $(git commit -qm x; pwd) status"] {
            assert_eq!(whole(as_typed), as_typed);
        }
    }

    #[test]
    fn a_folder_is_written_out_or_it_is_the_one_the_line_stands_in() {
        let env = Env::default();
        let from = if cfg!(windows) { "C:\\r" } else { "/r" };
        let at = |folders: &[&str]| {
            let options: Vec<GitOption> = folders.iter().map(|value| GitOption { flag: "-C".into(), value: value.to_string() }).collect();
            acts_in(&options, from, &env).remove(0)
        };
        assert_eq!(at(&[]), from);
        assert_eq!(at(&["a", "../b"]), resolve(Style::native(), from, &["b"]));
        for unknown in ["$R", "${R}/a", "`pwd`", "~/a", "a*", "{a,b}", "(Get-Location)"] {
            assert_eq!(at(&[unknown]), from, "{unknown}");
            assert_eq!(at(&["a", unknown]), from, "{unknown}");
        }
    }
}
