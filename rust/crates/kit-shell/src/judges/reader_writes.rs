//! What makes a command that usually only reads write a file or run a program, and the text a `case` arm or a `function`
//! body still runs (KIT-D217: stricter than hooks/lib/inert-command.mjs).

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use super::reader_options::{operands, RG, SORT, TREE, UNIQ};
use super::redirect_operands::without_redirects;
use super::sed_script::sed_writes;

static FUNCTION_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9_:.-]+(?:\(\))?\{?$"));

/// True when the shell puts a value into `line`: a `$` expansion or a backtick that single quotes and escapes do not
/// hold. A `$` that names nothing, as at the end of a pattern, is itself.
fn shell_fills(line: &str) -> bool {
    let mut chars = line.chars().peekable();
    let (mut single, mut double) = (false, false);
    while let Some(c) = chars.next() {
        match c {
            '\'' if !double => single = !single,
            _ if single => {}
            '\\' => {
                chars.next();
            }
            '"' => double = !double,
            '`' => return true,
            '$' if chars.peek().is_some_and(|&n| n.is_ascii_alphanumeric() || "_{(@*#?!-".contains(n)) => return true,
            '$' if !double && chars.peek() == Some(&'\'') => return true,
            _ => {}
        }
    }
    false
}

/// True when the arguments of the reader `leader` make it write a file or run a program. `line` is the segment as it
/// was typed: a value the shell fills in may be any option or script.
pub(super) fn writes_or_runs(leader: &str, args: &[String], line: &str) -> bool {
    let leader = leader.to_ascii_lowercase();
    if ["sort", "uniq", "rg", "tree", "sed"].contains(&leader.as_str()) && shell_fills(line) {
        return true;
    }
    let args = without_redirects(args);
    match leader.as_str() {
        // `/O file` is the output switch of the Windows sort.
        "sort" => operands(&args, &SORT).is_none_or(|files| files.iter().any(|f| f.eq_ignore_ascii_case("/o"))),
        // uniq writes its second operand, and a glob or a variable may stand for two.
        "uniq" => operands(&args, &UNIQ)
            .is_none_or(|files| files.len() > 1 || files.iter().any(|f| f.contains(['*', '?', '{', '$']))),
        "tree" => operands(&args, &TREE).is_none(),
        "rg" => operands(&args, &RG).is_none(),
        "sed" => sed_writes(&args),
        _ => false,
    }
}

/// The commands of a `case` line's arm, empty when the line holds none; `None` when the pattern cannot be told from
/// the commands. `words` starts with `case`.
pub(super) fn case_arm(words: &[String]) -> Option<String> {
    let Some(at) = words.iter().skip(2).position(|w| w == "in").map(|at| at + 2) else {
        return (words.len() <= 2).then(String::new);
    };
    let Some((pattern_word, arm)) = words[at + 1..].split_first() else { return Some(String::new()) };
    if arm.is_empty() && !pattern_word.contains(')') {
        return Some(String::new());
    }
    let closes = pattern_word.ends_with(')')
        && pattern_word.matches(')').count() == 1
        && !pattern_word.contains(char::is_whitespace);
    closes.then(|| arm.join(" "))
}

/// The arm of a line that opens with `in`, the `case` word on the line before. A `for` list closes no pattern.
pub(super) fn in_arm(words: &[String]) -> Option<String> {
    if !words.iter().any(|word| word.contains(')')) {
        return Some(String::new());
    }
    let case: Vec<String> = ["case".to_string(), String::new()].into_iter().chain(words.iter().cloned()).collect();
    case_arm(&case)
}

/// The commands a `function name` line holds after the name; `None` when the name cannot be told from them. `words`
/// starts with `function`.
pub(super) fn function_body(words: &[String]) -> Option<String> {
    let Some(name) = words.get(1) else { return Some(String::new()) };
    let rest = &words[2..];
    let rest = rest.strip_prefix(&["()".to_string()]).unwrap_or(rest);
    FUNCTION_NAME.is_match(name).then(|| rest.join(" "))
}
