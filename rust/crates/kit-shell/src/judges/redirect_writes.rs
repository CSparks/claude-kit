//! The files a shell command's own `>` redirects name (hooks/lib/redirect-writes.mjs).
//!
//! The scan fails closed: nothing for a command whose control flow or quoting it cannot place (a heredoc, an escape
//! before a quote, a reserved word, a `{ }` group, a `( )` subshell or function, `[[` or `((`, a backslash-escaped `>`),
//! and only a plain `>` (also `2>`, `&>`) in a simple command counts.

use std::sync::LazyLock;

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::Env;
use regex::{Captures, Regex};

use crate::js;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::{segments, to_path};

use super::{around, pattern};

const ALLOWED_OPERATORS: [&str; 3] = ["start", ";", "&&"];

static UNRESOLVABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)[$`*?]|^&|^/dev/|^nul$"));
static TRUNCATING_REDIRECT: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| around(&format!(r#"(?<!>)>(?![>&|])[{s}]*([^{s}"'|;&<>)`]+)"#, s = js::SPACE_CLASS)));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?:^|[{}])#", js::SPACE_CLASS)));
static QUOTED_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|'[^']*'"#));
static CONTROL_FLOW: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let edge = format!("{};&|", js::SPACE_CLASS);
    let reserved = format!(
        "(?:^|[{edge}])(?:if|then|elif|else|fi|while|until|for|do|done|case|esac|select|function|time|coproc)(?=$|[{edge}])"
    );
    let group = format!(r"(?:^|[{edge}])[{{}}](?=$|[{edge}])|[()]|\[\[|\(\(");
    around(&format!("{reserved}|{group}"))
});

fn blank_quoted(text: &str) -> String {
    QUOTED_SPAN.replace_all(text, |span: &Captures| " ".repeat(span[0].encode_utf16().count())).into_owned()
}

/// `(target, segment index)` of every plain redirect.
fn truncating_targets(command: &str, shell: &str, env: &Env) -> Vec<(String, usize)> {
    let segs = segments(command, shell);
    if segs.ambiguous()
        || command.contains("<<")
        || command.contains(r"\>")
        || CONTROL_FLOW.is_match(&blank_quoted(command)).unwrap_or(true)
        || !segs.parts.iter().all(|s| ALLOWED_OPERATORS.contains(&s.after))
    {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (index, seg) in segs.parts.iter().enumerate() {
        let part = blank_quoted(&seg.text);
        if COMMENT.is_match(&part) {
            continue;
        }
        for m in TRUNCATING_REDIRECT.captures_iter(&part).map_while(Result::ok) {
            let Some(target) = m.get(1).map(|g| g.as_str()).filter(|t| !UNRESOLVABLE.is_match(t)) else { continue };
            found.push((to_path(target, env), index));
        }
    }
    found
}

/// Absolute paths the command redirects into, whether or not the redirect ran. A relative target is resolved against
/// the directory after the `cd` segments before its segment, and against each of `bases`.
pub fn redirected_files(command: &str, start: &str, shell: &str, bases: &[String], env: &Env) -> Vec<String> {
    let style = Style::native();
    let mut files: Vec<String> = Vec::new();
    let mut add = |file: String| {
        if !files.contains(&file) {
            files.push(file);
        }
    };
    for (target, index) in truncating_targets(command, shell, env) {
        if is_absolute(style, &target) {
            add(target);
            continue;
        }
        let here = command_cwd(command, start, Some(index), shell, env);
        for dir in std::iter::once(&here).chain(bases) {
            add(resolve(style, dir, &[&target]));
        }
    }
    files
}
