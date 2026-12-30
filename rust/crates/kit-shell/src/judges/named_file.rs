//! Whether a shell command that names one guarded file may write it: every part of the command that names the file must be a
//! plain read. Missed: a name built from pieces, a variable or a glob, and a script file that names it.

use std::sync::LazyLock;

use regex::Regex;

use crate::command_lead::{command_word_index, WalkOptions};
use crate::git_subcommand::git_command;
use crate::shell_lexer::{words, LexOptions};
use crate::shell_segments::{blind_segments, segments};

/// Commands that write no file they are given; a redirect is judged apart.
const READERS: &[&str] = &[
    "cat", "head", "tail", "type", "get-content", "gc", "grep", "rg", "findstr", "select-string", "sls", "less", "more", "jq", "ls",
    "dir", "stat", "wc", "diff", "cmp", "file", "test", "[", "get-item", "test-path", "resolve-path", "echo", "printf", "q", "t", "cap",
];
/// The git subcommands that change no file they are given.
const GIT_READERS: &[&str] = &[
    "add", "blame", "branch", "cat-file", "check-ignore", "commit", "diff", "grep", "hash-object", "log", "ls-files", "ls-tree", "notes",
    "push", "rev-parse", "show", "status", "tag",
];
/// The kit's own commands, run through node, whose arguments are text.
const KIT_SCRIPTS: &[&str] = &["q.mjs", "t.mjs", "cap.mjs"];

/// PowerShell's `$name =` before the command whose output it keeps.
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\$[\w:]+\s*=\s*").expect("a fixed pattern"));

/// The last part of a path or program name, in small letters and without `.exe`.
pub fn base(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    name.strip_suffix(".exe").map_or_else(|| name.clone(), str::to_string)
}

fn git_reads(args: &[String]) -> bool {
    let call = git_command(args);
    GIT_READERS.contains(&call.sub.as_str()) && !call.args.iter().any(|w| w.starts_with("--output"))
}

/// The value of `flag`, written as the next word or behind `=`.
fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().enumerate().find_map(|(at, word)| match word.strip_prefix(flag)? {
        "" => args.get(at + 1).map(String::as_str),
        rest => rest.strip_prefix('='),
    })
}

/// `-i` alone or in a cluster (`-ni`, `-Ei`).
fn edits_in_place(word: &str) -> bool {
    word.starts_with("--in-place") || (word.starts_with('-') && !word.starts_with("--") && word.contains('i'))
}

pub struct NamedFile {
    name: &'static str,
    /// The end of its path where it is guarded, in small letters with forward slashes.
    in_place: &'static str,
    /// A redirect whose target word holds the name.
    redirected_onto: Regex,
}

impl NamedFile {
    pub fn new(name: &'static str, in_place: &'static str) -> NamedFile {
        let file = regex::escape(name);
        let onto = format!(r#"(?i)>[>|]?\s*(?:"[^"]*{file}|'[^']*{file}|[^\s;&|<>"']*(?:"[^"]*")?[^\s;&|<>"']*{file})"#);
        NamedFile { name, in_place, redirected_onto: Regex::new(&onto).expect("a fixed pattern") }
    }

    pub fn is_in(&self, text: &str) -> bool {
        text.as_bytes().windows(self.name.len()).any(|part| part.eq_ignore_ascii_case(self.name.as_bytes()))
    }

    /// A copy that reads the file in place and writes elsewhere. A copy kept under the same name may go back over it.
    fn is_copied_away(&self, args: &[String]) -> bool {
        let to = args.iter().position(|w| w.len() > 1 && "-destination".starts_with(&w.to_ascii_lowercase())).map(|at| at + 1);
        let to = to.or_else(|| args.iter().rposition(|w| !w.starts_with('-')));
        let into_folder = args.iter().any(|w| w.starts_with("-t") || w.starts_with("--target-directory"));
        !into_folder
            && to.and_then(|at| args.get(at)).is_some_and(|w| !self.is_in(w))
            && args.iter().filter(|w| self.is_in(w)).all(|w| w.replace('\\', "/").to_ascii_lowercase().contains(self.in_place))
    }

    /// `python -m json.tool <file>`; a second file is written.
    fn is_printed(&self, args: &[String]) -> bool {
        matches!(args, [m, tool, rest @ ..] if m == "-m" && tool == "json.tool"
            && !rest.iter().filter(|w| !w.starts_with('-')).skip(1).any(|w| self.is_in(w)))
    }

    /// `builds --run` runs its text, so that is judged as a command of its own; `--out` is written.
    fn is_read_by_builds(&self, args: &[String]) -> bool {
        !flag_value(args, "--run").is_some_and(|text| self.is_written_by(text, "bash")) && !flag_value(args, "--out").is_some_and(|out| self.is_in(out))
    }

    fn is_plain_read(&self, segment: &str, options: LexOptions) -> bool {
        if self.redirected_onto.is_match(segment) {
            return false;
        }
        let assigned = if options.shell == "powershell" { ASSIGNED.find(segment).map_or(0, |found| found.end()) } else { 0 };
        let tokens = words(&segment[assigned..], options);
        let mut words: Vec<String> = tokens.into_iter().filter(|t| !t.redirect).map(|t| t.literal).collect();
        let Some(at) = command_word_index(&words, &WalkOptions::default()) else { return false };
        let args = words.split_off(at + 1);
        let tool = words.pop().map_or_else(String::new, |w| base(&w));
        if words.iter().any(|w| self.is_in(w)) {
            return false;
        }
        match tool.as_str() {
            "sed" => !args.iter().any(|w| edits_in_place(w)),
            "git" => git_reads(&args),
            "builds" => self.is_read_by_builds(&args),
            "node" => args.first().is_some_and(|script| KIT_SCRIPTS.contains(&base(script).as_str())),
            "cp" | "copy" | "cpi" | "copy-item" => self.is_copied_away(&args),
            "python" | "python3" | "py" => self.is_printed(&args),
            tool => READERS.contains(&tool),
        }
    }

    /// Whether a part of `command` names the file and is no plain read of it.
    pub fn is_written_by(&self, command: &str, shell: &str) -> bool {
        if !self.is_in(command) {
            return false;
        }
        let read = segments(command, shell);
        let options = LexOptions { shell, blind: read.ambiguous(), flat: false };
        let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
        parts.iter().any(|part| self.is_in(&part.text) && !self.is_plain_read(&part.text, options))
    }
}
