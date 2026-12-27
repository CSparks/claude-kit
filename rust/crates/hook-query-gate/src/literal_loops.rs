//! The files a loop variable names when the loop ranges over words written out (`for f in a.txt b.txt`). It fails closed:
//! a word that holds anything a shell expands, a second loop over the name, or any other mention of the name leaves the
//! variable as written.

use std::sync::LazyLock;

use kit_shell::js;
use kit_shell::temp_variables::may_rebind;
use regex::Regex;

use crate::text::pattern;

static OPENER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:for|while|until|select)(?:[{S}(]|$)"));
static CLOSER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^done(?:[^0-9A-Za-z_-]|$)"));
/// A tilde inside a word is no expansion: the short form of a Windows folder name holds one.
static HEAD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^for[{S}]+([A-Za-z_][0-9A-Za-z_]*)[{S}]+in((?:[{S}]+[0-9A-Za-z_./:-][0-9A-Za-z_./:~-]*)+)$"));
/// Commands that set a variable they name or could hide its name in a flag, and shell arithmetic.
static SETTER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u:\b)(?:read|mapfile|readarray|getopts|unset|let)(?-u:\b)|(?-u:\b)printf[{S}]+-v|\(\("));

/// One loop the judged segment stands in.
pub struct OpenLoop {
    name: String,
    /// Empty where the loop's words are not written out.
    words: Vec<String>,
}

/// Follows the loops from one segment to the next.
pub fn follow(open: &mut Vec<OpenLoop>, segment: &str) {
    if CLOSER.is_match(segment) {
        open.pop();
    } else if OPENER.is_match(segment) {
        let head = HEAD.captures(js::trim(segment));
        let words = head.as_ref().map(|h| js::split_space(&h[2]).filter(|w| !w.is_empty()).map(str::to_string).collect());
        open.push(OpenLoop { name: head.map_or_else(String::new, |h| h[1].to_string()), words: words.unwrap_or_default() });
    }
}

/// The name stands nowhere in the command but in one loop head, in plain references and as a flag's letter.
fn is_only_the_loops(name: &str, command: &str) -> bool {
    let without = |text: &str, source: &str| pattern(source).replace_all(text, " ").into_owned();
    let heads = pattern(&format!(r"(?-u:\b)for[{{S}}]+{name}[{{S}}]+in(?-u:\b)"));
    let rest = without(&heads.replace(command, " "), &format!(r"\$\{{{name}\}}|\${name}(?-u:\b)"));
    let mention = pattern(&format!(r"(?:^|[^0-9A-Za-z_-]){name}(?:[^0-9A-Za-z_]|$)"));
    !mention.is_match(&rest) && !SETTER.is_match(command) && !may_rebind(command)
}

/// Every path `path` names in the loops around it; `path` itself where no loop settles it.
pub fn readings(path: &str, open: &[OpenLoop], command: &str) -> Vec<String> {
    let mut paths = vec![path.to_string()];
    for looped in open.iter().filter(|l| !l.words.is_empty()) {
        let reference = pattern(&format!(r"\$\{{{0}\}}|\${0}(?-u:\b)", looped.name));
        if !reference.is_match(path) || !is_only_the_loops(&looped.name, command) {
            continue;
        }
        paths = paths.iter().flat_map(|p| looped.words.iter().map(|w| reference.replace_all(p, regex::NoExpand(w)).into_owned())).collect();
    }
    paths
}
