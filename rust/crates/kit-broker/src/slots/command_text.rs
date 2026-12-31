//! A build's command as records and log lines show it, with nothing secret in it. Every place that writes a command takes its
//! text from here; `shownArgs` in scripts/broker/build-classify.mjs is the same rule for the Node runner's hold.
//!
//! Only a call of a subcommand the rule knows is shown whole: of any other, a project's alias too, all behind its name is a
//! count of words. What a program is given is a count as well, a test filter stays readable, and the value of anything named
//! like a secret is masked everywhere.

use std::sync::LazyLock;

use regex::{Captures, Regex};

pub const MASK: &str = "***";
pub const COMMAND_CHARS: usize = 300;
/// A name that holds one of these names a secret.
const SECRET_PARTS: [&str; 7] = ["token", "secret", "password", "passwd", "passphrase", "credential", "authoriz"];
/// A word of a name that is one of these does, too.
const SECRET_WORDS: [&str; 7] = ["auth", "pass", "pwd", "pat", "bearer", "cookie", "cookies"];

/// The subcommands whose words behind `--` are test filters.
const FILTERED: [&str; 4] = ["test", "bench", "nextest", "cargo-nextest"];
const RUN: &str = "run";
/// The others the rule knows.
const SHOWN: [&str; 12] = ["build", "check", "clippy", RUN, "ndk", "cargo-ndk", "doc", "install", "fix", "rustc", "rustdoc", "clean"];

/// The options cargo takes ahead of its subcommand, and those of `cargo run`: each with a value in the next word, then alone.
const GLOBAL_VALUE: [&str; 5] = ["--config", "-Z", "-C", "--color", "--manifest-path"];
const GLOBAL_ALONE: [&str; 5] = ["--locked", "--offline", "--frozen", "--verbose", "--quiet"];
const RUN_VALUE: [&str; 13] =
    ["-p", "--package", "--bin", "--example", "-F", "--features", "-j", "--jobs", "--profile", "--target", "--target-dir", "--message-format", "--lockfile-path"];
const RUN_ALONE: [&str; 6] = ["-r", "--release", "--all-features", "--no-default-features", "--keep-going", "--ignore-rust-version"];
static SHORT_ALONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-(?:[vq]+|j[0-9]+|[ZC].+)$").expect("fixed pattern"));

static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z0-9_.-]+)["'\s]*([=:])"#).expect("fixed pattern"));
static URL_USER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(://)[^\s"'<>]*@"#).expect("fixed pattern"));
/// What the tokens of common services look like.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    let forms = r"\b(?:(?:gh[pousr]_|github_pat_|glpat-|sk-|xox[abprs]-|eyJ)[A-Za-z0-9_-]{16,}|cio[A-Za-z0-9]{32}|AKIA[A-Z0-9]{16})";
    Regex::new(forms).expect("fixed pattern")
});
/// Words that were counted when the text was written.
static COUNTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<[0-9]+ words>$").expect("fixed pattern"));

pub fn cut(text: &str) -> String {
    text.chars().take(COMMAND_CHARS).collect()
}

/// `text` without what is a secret by its form alone: the user part of a URL and the tokens of common services.
pub fn without_plain_secrets(text: &str) -> String {
    let text = URL_USER.replace_all(text, |found: &Captures| format!("{}{MASK}@", &found[1]));
    TOKEN.replace_all(&text, MASK).into_owned()
}

fn names_a_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(['-', '_', '.']);
    SECRET_PARTS.iter().any(|part| name.contains(part)) || words.any(|word| SECRET_WORDS.contains(&word) || word.ends_with("key") || word.ends_with("keys"))
}

/// `text` with all that follows the first secret's name and its `=` or `:` masked. The `::` of a test's path gives no name a
/// value.
fn masked(text: &str) -> String {
    let gives_value = |found: &Captures| {
        let sign = found.get(2).expect("the pattern has it");
        let is_path = sign.as_str() == ":" && text[sign.end()..].starts_with(':');
        (!is_path && names_a_secret(&found[1])).then(|| sign.end())
    };
    match NAMED.captures_iter(text).find_map(|found| gives_value(&found)) {
        Some(end) => without_plain_secrets(&text[..end]) + MASK,
        None => without_plain_secrets(text),
    }
}

/// How many words cargo reads as the option `word`, its value included; `None` when it is no option known here.
fn option_words(word: &str, is_run: bool) -> Option<usize> {
    let knows = |global: &[&str], run: &[&str], name: &str| global.contains(&name) || is_run && run.contains(&name);
    let takes_value = |name: &str| knows(&GLOBAL_VALUE, &RUN_VALUE, name);
    match word.split_once('=') {
        Some((name, _)) if name.starts_with("--") && takes_value(name) => Some(1),
        _ if takes_value(word) => Some(2),
        _ if knows(&GLOBAL_ALONE, &RUN_ALONE, word) || SHORT_ALONE.is_match(word) => Some(1),
        _ => None,
    }
}

/// Where the subcommand stands; `None` behind an option not known here.
fn subcommand_at(words: &[&str]) -> Option<usize> {
    let mut at = 0;
    while words.get(at)?.starts_with(['+', '-']) {
        at += if words[at].starts_with('+') { 1 } else { option_words(words[at], false)? };
    }
    Some(at)
}

/// Where the words of the program begin, `words.len()` when it is given none: behind `--`, and for a run at the first word
/// that is neither an option of cargo nor its value.
fn given_from(words: &[&str], at: usize, sub: &str) -> usize {
    let mut next = at + 1;
    while next < words.len() {
        if words[next] == "--" {
            return next + 1;
        }
        next += if sub != RUN {
            1
        } else {
            match option_words(words[next], true) {
                // An option whose value is missing.
                Some(2) if words.get(next + 1) == Some(&"--") => 1,
                Some(count) => count,
                None => return next,
            }
        };
    }
    words.len()
}

/// The words of a call after the tool's name; `sub` is the subcommand of cargo it names, empty for a project's alias.
/// `is_split` when a word may be a part of an argument: then the value of a secret flag has no known end, and the text ends
/// there.
fn shown(words: &[&str], sub: &str, is_split: bool) -> Vec<String> {
    let Some(at) = subcommand_at(words) else { return Vec::new() };
    let (own, given) = match sub {
        sub if FILTERED.contains(&sub) => (words, &words[words.len()..]),
        sub if SHOWN.contains(&sub) => words.split_at(given_from(words, at, sub)),
        _ => words[at..].split_at(1),
    };
    let mut out = Vec::new();
    let mut is_value = false;
    for word in own {
        if is_value {
            out.push(MASK.to_string());
            if is_split {
                return out;
            }
            is_value = false;
        } else {
            out.push(masked(word));
            is_value = word.starts_with('-') && !word.contains(['=', ':']) && names_a_secret(word);
        }
    }
    if !given.is_empty() {
        let text = given.join(" ");
        out.push(if COUNTED.is_match(&text) { text } else { format!("<{} words>", given.len()) });
    }
    out
}

fn text_of(tool: &str, words: &[&str], sub: &str, is_split: bool) -> String {
    let mut text = vec![tool.to_string()];
    text.extend(shown(words, sub, is_split));
    cut(&text.join(" "))
}

/// `cargo` with `args`, which name the subcommand `sub` of cargo, empty for a project's alias: no program path and no secret.
pub fn command_text(args: &[String], sub: &str) -> String {
    tool_text("cargo", args, sub)
}

/// `command_text` of a call of `tool`, cargo or a tool that starts it, which is its own subcommand.
pub fn tool_text(tool: &str, args: &[String], sub: &str) -> String {
    text_of(tool, &args.iter().map(String::as_str).collect::<Vec<_>>(), sub, false)
}

/// The command in the label of a hold, which a runner without this rule may have written. `cwd` is the folder the Node
/// runner puts before it. Nobody judged it, so a short name, which a project may have given an alias, is not known.
pub fn label_text(label: &str, cwd: &str) -> String {
    let command = label.strip_prefix(cwd).and_then(|rest| rest.strip_prefix(": ")).unwrap_or(label);
    let safe = masked(command);
    let words: Vec<&str> = safe.split(' ').collect();
    let (tool, words) = (words[0], &words[1..]);
    match tool {
        "cargo" => text_of(tool, words, subcommand_at(words).map_or("", |at| words[at]), true),
        "cargo-nextest" | "cargo-ndk" => text_of(tool, words, tool, true),
        _ => cut(tool),
    }
}

#[cfg(test)]
#[path = "command_text_tests.rs"]
mod tests;
