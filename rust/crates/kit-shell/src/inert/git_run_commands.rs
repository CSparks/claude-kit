//! The git subcommands that run a command the caller names. A gate that judges the file writes of a shell command must
//! judge the command such a call runs as it would judge it typed alone.

use super::git_safe_options::unlisted_option;
use crate::command_lead::command_name;
use crate::git_subcommand::{git_command, GitCommand};
use crate::js;
use crate::lead_command_walk::{cleaned, command_tokens};
use crate::shell_segments::dequoted;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunCommands {
    /// The shell commands the call runs in the directory it was started from (`rebase -x|--exec`, `bisect run`).
    pub texts: Vec<String>,
    /// Why the call cannot be judged by its command; empty when it can or runs none.
    pub problem: String,
}

impl RunCommands {
    fn refused(problem: impl Into<String>) -> Self {
        RunCommands { texts: Vec::new(), problem: problem.into() }
    }
}

/// The git call of one segment read from its quote-aware tokens; `None` when the segment runs no git.
pub fn raw_git_call(text: &str) -> Option<GitCommand> {
    let tokens = command_tokens(text);
    let is_git = |t: &String| {
        let clean = cleaned(std::slice::from_ref(t));
        command_name(clean.first().map_or("", String::as_str)).eq_ignore_ascii_case("git")
    };
    let at = tokens.iter().position(is_git)?;
    let words: Vec<String> = tokens[at + 1..].iter().map(|t| dequoted(t)).collect();
    Some(git_command(&words))
}

fn quoted(word: &str) -> String {
    let needs = |c: char| js::is_space(c) || "\"'$`;&|<>()".contains(c);
    if !word.contains(needs) {
        word.to_string()
    } else if word.contains('"') {
        format!("'{word}'")
    } else {
        format!("\"{word}\"")
    }
}

fn as_text(words: &[String]) -> String {
    match words {
        [only] => only.clone(),
        _ => words.iter().map(|w| quoted(w)).collect::<Vec<_>>().join(" "),
    }
}

/// The text after the first letter of `flags` in a single-dash token, when only letters stand before it. Git reads the
/// rest of a bundle as that flag's value, whatever it holds.
fn short_value<'a>(token: &'a str, flags: &[char]) -> Option<&'a str> {
    let bundle = token.strip_prefix('-')?;
    let at = bundle.find(flags)?;
    bundle[..at].bytes().all(|c| c.is_ascii_alphabetic()).then(|| &bundle[at + 1..])
}

/// `--name[=value]` where git takes `name` as `full` or a shortening of it of at least `least` letters.
fn long_value<'a>(token: &'a str, full: &str, least: usize) -> Option<Option<&'a str>> {
    let body = token.strip_prefix("--")?;
    let (name, value) = body.split_once('=').map_or((body, None), |(n, v)| (n, Some(v)));
    (name.len() >= least && full.starts_with(name)).then_some(value)
}

/// The values `-x` and `--exec` give a rebase. `--e` alone is ambiguous to git, `--ex` is not.
fn rebase_execs(args: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest_args = args.iter();
    while let Some(token) = rest_args.next() {
        if token == "--" {
            break;
        }
        let attached = match long_value(token, "exec", 2) {
            Some(value) => value,
            None => match short_value(token, &['x']) {
                Some(rest) => Some(rest).filter(|r| !r.is_empty()),
                None => continue,
            },
        };
        found.push(attached.map_or_else(|| rest_args.next().cloned().unwrap_or_default(), str::to_string));
    }
    found
}

/// The command operand is missing or is itself a variable or substitution.
fn not_extractable(text: &str) -> bool {
    let start = text.trim_start_matches(js::is_space);
    start.is_empty() || start.starts_with(['$', '`', '('])
}

fn unreadable(what: &str) -> String {
    format!("{what} with a command operand this gate cannot read")
}

/// `-t`, `-x`, `--tool` or `--extcmd`: bundled, with its value attached, or shortened.
fn tool_flag(arg: &str) -> bool {
    short_value(arg, &['t', 'x']).is_some()
        || long_value(arg, "tool", 1).is_some()
        || long_value(arg, "extcmd", 1).is_some()
}

/// An option whose value is a program: its long name, the shortest prefix git takes for it, and its short letter.
struct ProgramOption {
    long: &'static str,
    least: usize,
    short: Option<char>,
}

const fn option(long: &'static str, least: usize) -> ProgramOption {
    ProgramOption { long, least, short: None }
}

/// The subcommands that talk to another repository, where an `ext::` address is a command git runs.
const TRANSPORTS: &[&str] = &[
    "archive", "clone", "config", "fetch", "fetch-pack", "ls-remote", "pull", "push", "remote", "send-pack",
    "submodule",
];
const EXT_TRANSPORT: &str = "ext::";
/// Letters of `git grep` that take the rest of their bundle as a value, so a later `O` is text.
const GREP_VALUE_LETTERS: [char; 6] = ['e', 'f', 'A', 'B', 'C', 'm'];

fn program_options(sub: &str) -> &'static [ProgramOption] {
    const UPLOAD: ProgramOption = option("upload-pack", 3);
    const RECEIVE: ProgramOption = option("receive-pack", 4);
    const EXEC: ProgramOption = option("exec", 2);
    match sub {
        "grep" => &[ProgramOption { long: "open-files-in-pager", least: 3, short: Some('O') }],
        "clone" => &[ProgramOption { long: "upload-pack", least: 3, short: Some('u') }],
        "fetch" | "pull" => &[UPLOAD],
        "fetch-pack" | "ls-remote" => &[UPLOAD, EXEC],
        "push" | "send-pack" => &[RECEIVE, EXEC],
        "archive" => &[EXEC],
        _ => &[],
    }
}

/// The program each such option of the call names; empty for one that names none.
fn program_values(sub: &str, args: &[String]) -> Vec<String> {
    let options = program_options(sub);
    let mut found = Vec::new();
    let mut rest = args.iter();
    while let Some(token) = rest.next() {
        if token == "--" {
            break;
        }
        for option in options {
            if let Some(value) = long_value(token, option.long, option.least) {
                found.push(value.map_or_else(|| rest.clone().next().cloned().unwrap_or_default(), str::to_string));
                break;
            }
            let Some(letter) = option.short else { continue };
            let Some(value) = short_value(token, &[letter]) else { continue };
            let before = &token[1..token.len() - value.len() - 1];
            if sub == "grep" && before.contains(GREP_VALUE_LETTERS) {
                continue;
            }
            // grep takes the pager only attached; clone takes the next word.
            let separate = value.is_empty() && sub != "grep";
            found.push(if separate { rest.clone().next().cloned().unwrap_or_default() } else { value.to_string() });
        }
    }
    found
}

/// The commands the `ext::` addresses of the call hold.
fn ext_commands(sub: &str, args: &[String]) -> Vec<String> {
    if !TRANSPORTS.contains(&sub) {
        return Vec::new();
    }
    args.iter()
        .filter_map(|arg| {
            let address = arg.split_once('=').filter(|_| arg.starts_with('-')).map_or(arg.as_str(), |(_, v)| v);
            address.strip_prefix(EXT_TRANSPORT).map(str::to_string)
        })
        .collect()
}

/// A call whose option or address names a program; it is judged as a command and refused by the allow-list.
fn runs_program(sub: &str, args: &[String]) -> Option<RunCommands> {
    let mut texts = program_values(sub, args);
    texts.extend(ext_commands(sub, args));
    if texts.is_empty() {
        return None;
    }
    texts.retain(|t| !t.is_empty());
    Some(RunCommands { texts, problem: format!("git {sub} with an option or address that names a program to run") })
}

/// With `blind` (the quoting is not trusted) any call that runs a command is refused.
pub fn git_run_commands(git: &GitCommand, blind: bool) -> RunCommands {
    let sub = git.sub.as_str();
    let args = &git.args;
    let first = args.iter().find(|a| !a.starts_with('-')).map_or("", String::as_str);
    let found = runs_program(sub, args).unwrap_or_else(|| match sub {
        "submodule" if first == "foreach" => {
            RunCommands::refused("git submodule foreach, which runs its command inside each submodule directory")
        }
        "for-each-repo" => {
            RunCommands::refused("git for-each-repo, which runs git in every repository a configuration key lists")
        }
        "filter-branch" => RunCommands::refused("git filter-branch, which runs shell filters over every commit"),
        "send-email" => RunCommands::refused("git send-email, which runs the programs its options and configuration name"),
        "hook" => RunCommands::refused("git hook, which runs a hook program"),
        "difftool" | "mergetool" if args.iter().any(|a| tool_flag(a)) => RunCommands::refused(format!(
            "git {sub} with a tool or command option, which runs a program git is not shown here"
        )),
        "rebase" => {
            let texts = rebase_execs(args);
            let problem = if texts.iter().any(|t| not_extractable(t)) { unreadable("git rebase --exec") } else { String::new() };
            RunCommands { texts, problem }
        }
        "bisect" if first == "run" => {
            let from = args.iter().position(|a| a == "run").map_or(0, |at| at + 1);
            let text = as_text(&args[from..]);
            let problem = if not_extractable(&text) { unreadable("git bisect run") } else { String::new() };
            RunCommands { texts: vec![text], problem }
        }
        _ => RunCommands::default(),
    });
    let mut found = found;
    if let Some(option) = unlisted_option(sub, args).filter(|_| found.problem.is_empty()) {
        found.problem = format!("git {sub} with the option {option}, not one known to run no program");
    }
    if blind && (!found.texts.is_empty() || !found.problem.is_empty()) {
        let problem = if found.problem.is_empty() {
            format!("git {sub} runs a command and the quoting of this line cannot be trusted")
        } else {
            found.problem
        };
        return RunCommands::refused(problem);
    }
    found
}
