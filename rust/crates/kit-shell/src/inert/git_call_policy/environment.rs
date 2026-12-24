//! Whether a command reaches the environment of a git call. Telling a read from a change by the text of a command is
//! not sound, so any mention a git word follows counts.
//!
//! JavaScript's `i` flag is read by matching the text with its ASCII letters lowered; byte offsets are unchanged.

use std::sync::LazyLock;

use fancy_regex::{Regex, RegexBuilder};

use super::{allowed_name, GitLine, ALLOWED_ENV_NAMES, ALLOWED_ENV_PREFIXES};
use crate::command_leads::{data_blanked, without_data_segment_arguments};
use crate::js::{self, SPACE_CLASS};
use crate::lead_command_walk::NestedSegment;
use crate::shell_segments::shell_tokens;

const BACKTRACK_LIMIT: usize = 100_000_000;
/// `[\w-]`
const WORD_DASH: &str = "A-Za-z0-9_-";

/// `{S}` is `\s`'s members, `{W}` those of `[\w-]`.
fn pattern(source: &str) -> Regex {
    RegexBuilder::new(&source.replace("{S}", SPACE_CLASS).replace("{W}", WORD_DASH))
        .backtrack_limit(BACKTRACK_LIMIT)
        .build()
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

fn allowed_names(lowered: bool) -> String {
    let fold = |s: &str| if lowered { s.to_ascii_lowercase() } else { s.to_string() };
    let prefixes = ALLOWED_ENV_PREFIXES.iter().map(|p| fold(p)).collect::<Vec<_>>().join("|");
    let exact = ALLOWED_ENV_NAMES.iter().map(|n| fold(n)).collect::<Vec<_>>().join("|");
    format!("(?:(?:{prefixes})[A-Za-z0-9_]*|{exact})")
}

static ALLOWED_EXPORT: LazyLock<Regex> = LazyLock::new(|| {
    let value = r#"(?:"[^"$`\\]*"|'[^']*'|[^{S};&|$`"'\\()<>]*)"#;
    pattern(&format!(
        r"(?<![{{W}}])export((?:[{{S}}]+{}={value})+)[{{S}}]*(?=$|[;&|\n)])",
        allowed_names(false)
    ))
});
/// Matched against lowered text.
static ALLOWED_POWERSHELL_ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"\$env:{}[ \t]*=[ \t]*(?:"[^"$`\\]*"|'[^']*')[ \t]*(?=$|[;\n)])"#,
        allowed_names(true)
    ))
});

static SHELL_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?<![{W}])(?:export|setenv)(?![{W}])|(?<![{W}])set[{S}]+(?:[-+]|[^;&|\n]*-o[{S}]+(?:allexport|keyword))")
});
static POWERSHELL_ROUTES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\$env:|(?<![A-Za-z0-9_])env:|setenvironmentvariable|environment::|psprovider|psdrive")
});
static SHELL_DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    let start = r"(?:^|[;&|\n(){}!]|(?<![{W}])(?:then|do|else|elif|if|while|until|coproc)(?![{W}]))";
    let assignments = r"(?:[A-Za-z_][A-Za-z0-9_]*=[^{S}]*[{S}]+)*";
    let wrapper =
        r"(?<![{W}])(?:command|builtin|exec|eval|sudo|env|time|nohup|xargs|bash|sh|zsh|dash|ksh)(?![{W}])[^;&|\n]*?";
    pattern(&format!(
        r"(?:{start}[{{S}}]*{assignments}|{wrapper}[{{S}}]*)(?<![{{W}}])(declare|typeset|local)(?![{{W}}])"
    ))
});
/// An x flag marks the variable exported wherever the keyword stands.
static EXPORTING_DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?<![{W}])(declare|typeset|local)[{S}]+(?:-[A-Za-z]+[{S}]+)*-[A-Za-z]*x[A-Za-z]*(?![{W}])")
});
static ENVIRONMENT_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![{W}])environment(?![{W}])"));
/// The environment words a file or folder name can spell.
static PATH_COMPONENT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?<![^\\/'"])(?:environment|local|declare|typeset|export|setenv)(?![^\\/'".,;)])"#)
});
static GIT_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![{W}])git(?![{W}])"));
static BACKSLASHED_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^["']?[^\\"'{S}]+\\"#));
static ENV_WRAPPER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:[^\n\r\x{2028}\x{2029}]*[\\/])?env(?:\.exe)?$"));

fn blank(text: &str) -> String {
    " ".repeat(text.encode_utf16().count())
}

/// The text with each match of `re` in `searched` (the text, or its lowered twin) blanked.
fn blanked(text: &str, searched: &str, re: &Regex) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for found in re.find_iter(searched).map_while(Result::ok) {
        out.push_str(&text[from..found.start()]);
        out.push_str(&blank(&text[found.range()]));
        from = found.end();
    }
    out.push_str(&text[from..]);
    out
}

/// An export that sets only allowed names to literal values changes nothing git reads.
fn without_allowed_exports(text: &str) -> String {
    let text = blanked(text, text, &ALLOWED_EXPORT);
    blanked(&text, &text.to_ascii_lowercase(), &ALLOWED_POWERSHELL_ASSIGN)
}

/// A token with a slash, or a backslash after a first name, and neither `::` nor `Env:`, is a path.
fn is_path_token(token: &str) -> bool {
    let pathed = token.contains('/') || BACKSLASHED_PATH.is_match(token).unwrap_or(false);
    pathed && !token.contains("::") && !token.to_ascii_lowercase().contains("env:")
}

fn without_path_components(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let tokens = text.split(js::is_space).filter(|t| !t.is_empty());
    for token in tokens {
        let at = from + text[from..].find(token).unwrap_or(0);
        out.push_str(&text[from..at]);
        if is_path_token(token) {
            out.push_str(&blanked(token, &token.to_ascii_lowercase(), &PATH_COMPONENT));
        } else {
            out.push_str(token);
        }
        from = at + token.len();
    }
    out.push_str(&text[from..]);
    out
}

/// The token `re` finds in `candidate` when a git word follows it. A match that gives up names itself, which refuses.
fn token_before_git(candidate: &str, re: &Regex) -> Option<String> {
    let lower = candidate.to_ascii_lowercase();
    let found = match re.captures(&lower) {
        Ok(found) => found?,
        Err(_) => return Some("unreadable".to_string()),
    };
    let whole = found.get(0)?;
    if !GIT_WORD.is_match(&lower[whole.end()..]).unwrap_or(true) {
        return None;
    }
    let shown = found.get(1).unwrap_or(whole);
    Some(candidate[shown.range()].to_string())
}

/// The environment token of `text` that a git word follows. Each detector runs on the text as written and with quotes,
/// backslashes and backticks removed, after the components of path tokens are blanked.
fn environment_token_before_git(text: &str) -> Option<String> {
    let paths = without_path_components(text);
    let candidates = [paths.clone(), paths.replace(['\'', '"', '`', '\\'], "")];
    [&SHELL_WORDS, &POWERSHELL_ROUTES, &SHELL_DECLARATION, &EXPORTING_DECLARATION]
        .into_iter()
        .find_map(|re| candidates.iter().find_map(|c| token_before_git(c, re)))
        .or_else(|| token_before_git(&paths.replace(['\'', '"', '`'], ""), &ENVIRONMENT_WORD))
}

/// The name `NAME=value` or `NAME+=value` assigns.
fn assigned_name(word: &str) -> Option<&str> {
    let (name, _) = word.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    let starts = name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_');
    (starts && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some(name)
}

/// Words a command may stand behind.
const BEFORE_COMMAND: &[&str] = &["then", "do", "else", "elif", "if", "while", "until", "!", "{", "(", "time", "builtin", "command"];
/// The option letters of a builtin that reads into variables.
struct ReadOptions {
    flags: &'static str,
    /// Letters that take a value which is no variable name.
    values: &'static str,
}

/// `read -a` is left out of both: the word after it names an array, which is read as any other name.
const READ: ReadOptions = ReadOptions { flags: "ersa", values: "dinNptu" };
const MAPFILE: ReadOptions = ReadOptions { flags: "t", values: "dnOsuCc" };

/// Every word of the call that could be a name, when its options cannot be read.
fn possible_names(args: &[String]) -> Vec<String> {
    args.iter().filter(|a| !a.starts_with('-')).cloned().collect()
}

fn read_names(args: &[String], options: &ReadOptions) -> Vec<String> {
    let mut names = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let Some(bundle) = word.strip_prefix('-').filter(|b| !b.is_empty() && *b != "-") else {
            names.push(word.clone());
            continue;
        };
        for (at, letter) in bundle.char_indices() {
            if options.values.contains(letter) {
                if at + letter.len_utf8() == bundle.len() {
                    words.next();
                }
                break;
            }
            if !options.flags.contains(letter) {
                return possible_names(args);
            }
        }
    }
    names
}

/// The words without each redirect and its target.
fn without_redirects(tokens: Vec<String>) -> Vec<String> {
    let mut words = Vec::with_capacity(tokens.len());
    let mut target_next = false;
    for token in tokens {
        let operator = token.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
        if operator.starts_with(['<', '>']) {
            target_next = operator.trim_start_matches(['<', '>', '&', '|', '-']).is_empty();
        } else if target_next {
            target_next = false;
        } else {
            // A quoted word may be empty, and still takes its place.
            words.push(token.replace(['"', '\''], ""));
        }
    }
    words
}

/// The variables one command of its own sets or removes: a bare assignment, `read`, `unset`, `printf -v`, a loop.
fn changed_names(text: &str) -> Vec<String> {
    let words = without_redirects(shell_tokens(text));
    let start = words.iter().position(|w| !BEFORE_COMMAND.contains(&w.as_str())).unwrap_or(words.len());
    let words = &words[start..];
    let prefix = words.iter().take_while(|w| assigned_name(w).is_some()).count();
    let Some((verb, args)) = words[prefix..].split_first() else {
        return words.iter().filter_map(|w| assigned_name(w)).map(str::to_string).collect();
    };
    match verb.as_str() {
        "read" => read_names(args, &READ),
        "mapfile" | "readarray" => read_names(args, &MAPFILE),
        "unset" => args.iter().filter(|a| !a.starts_with('-')).cloned().collect(),
        "printf" => match args.first().and_then(|a| a.strip_prefix("-v")) {
            Some("") => args.get(1).cloned().into_iter().collect(),
            Some(name) => vec![name.to_string()],
            None => Vec::new(),
        },
        "for" | "select" => args.first().cloned().into_iter().collect(),
        "getopts" => args.get(1).cloned().into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A changed name git could read: one already in the environment, or one the text does not spell.
fn reaches_environment(name: &str, line: &GitLine) -> bool {
    name.contains(['$', '`']) || (!allowed_name(name) && in_environment(name, line))
}

fn in_environment(name: &str, line: &GitLine) -> bool {
    let windows = line.env.is_windows();
    line.env.iter().any(|(k, _)| if windows { k.to_lowercase() == name.to_lowercase() } else { k == name })
}

/// `parts` are every segment of the command and of each command text it runs.
pub(super) fn environment_problem(line: &GitLine, parts: &[NestedSegment]) -> String {
    let lead: Vec<String> = line.lead.iter().map(|w| w.replace(['"', '\''], "")).collect();
    if let Some(name) = lead.iter().filter_map(|w| assigned_name(w)).find(|n| !allowed_name(n)) {
        return format!("environment assignment {name}= in front of git");
    }
    let wrapper = line.lead.iter().position(|w| ENV_WRAPPER.is_match(&w.to_ascii_lowercase()).unwrap_or(true));
    if wrapper.is_some_and(|at| line.lead[at + 1..].iter().any(|w| w.starts_with('-'))) {
        return "options of env in front of git".to_string();
    }
    let token = std::iter::once(without_data_segment_arguments(line.raw))
        .chain(parts.iter().map(|part| data_blanked(&part.text)))
        .find_map(|text| environment_token_before_git(&without_allowed_exports(&text)));
    if let Some(token) = token {
        let prefixes = ALLOWED_ENV_PREFIXES.iter().map(|p| format!("{p}*")).collect::<Vec<_>>().join(", ");
        return format!("the environment is named in the same command (`{token}`): run the git call as its own command, with no environment variable read or set in the same command (only {prefixes} set to literal values may share it)");
    }
    parts
        .iter()
        .flat_map(|part| changed_names(&part.text))
        .find(|name| reaches_environment(name, line))
        .map_or_else(String::new, |name| format!("{name}= assigned in the same command, a name already in the environment"))
}
