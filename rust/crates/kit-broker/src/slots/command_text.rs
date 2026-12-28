//! A build's command as records and log lines show it, with nothing secret in it. Every place that writes a command takes its
//! text from here; `shownArgs` in scripts/broker/build-classify.mjs is the same rule for the Node runner's hold.

use std::sync::LazyLock;

use regex::{Captures, Regex};

pub const MASK: &str = "***";
pub const COMMAND_CHARS: usize = 300;
/// A name that holds one of these names a secret.
const SECRET_PARTS: [&str; 7] = ["token", "secret", "password", "passwd", "passphrase", "credential", "authoriz"];
/// A word of a name that is one of these does, too.
const SECRET_WORDS: [&str; 7] = ["auth", "pass", "pwd", "pat", "bearer", "cookie", "cookies"];

static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z0-9_.-]+)["'\s]*([=:])"#).expect("fixed pattern"));
static URL_USER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(://)[^\s"'<>]*@"#).expect("fixed pattern"));
/// What the tokens of common services look like.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    let forms = r"\b(?:(?:gh[pousr]_|github_pat_|glpat-|sk-|xox[abprs]-|eyJ)[A-Za-z0-9_-]{16,}|cio[A-Za-z0-9]{32}|AKIA[A-Z0-9]{16})";
    Regex::new(forms).expect("fixed pattern")
});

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

/// A word that says nothing of what it is, unlike a flag, a named value or a number.
fn is_bare(word: &str) -> bool {
    !word.starts_with('-') && !word.contains(['=', ':']) && word.parse::<f64>().is_err()
}

/// The words of a call after the tool's name. `is_split` when a word may be a part of an argument: then the value of a
/// secret flag has no known end, and all behind the flag is masked.
fn shown<'a>(words: impl IntoIterator<Item = &'a str>, is_split: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut sub = "";
    let (mut is_value, mut is_program) = (false, false);
    for word in words {
        // What `cargo login` is given, and what a program is given without a name, may be a secret.
        let is_unnamed = is_bare(word) && (sub == "login" || is_program && ["run", "r"].contains(&sub));
        if is_value || is_unnamed {
            out.push(MASK.to_string());
            if is_value && is_split {
                break;
            }
            is_value = false;
            continue;
        }
        out.push(masked(word));
        is_value = word.starts_with('-') && !word.contains(['=', ':']) && names_a_secret(word);
        is_program |= word == "--";
        if sub.is_empty() && !word.starts_with(['-', '+']) {
            sub = word;
        }
    }
    out
}

/// `cargo` with `args`: no program path, no folder and no secret.
pub fn command_text(args: &[String]) -> String {
    let mut words = vec!["cargo".to_string()];
    words.extend(shown(args.iter().map(String::as_str), false));
    cut(&words.join(" "))
}

/// The command in the label of a hold, which a runner without this rule may have written. `cwd` is the folder the Node
/// runner puts before it.
pub fn label_text(label: &str, cwd: &str) -> String {
    let command = label.strip_prefix(cwd).and_then(|rest| rest.strip_prefix(": ")).unwrap_or(label);
    let safe = masked(command);
    let mut words = safe.split(' ');
    let mut text = vec![words.next().unwrap_or_default().to_string()];
    text.extend(shown(words, true));
    cut(&text.join(" "))
}

#[cfg(test)]
#[path = "command_text_tests.rs"]
mod tests;
