//! What the retrieval gate's store rule needs to tell a search of the `.ai` item store from a plain read of one file
//! (hooks/lib/store-search.mjs). A glob is never one named file; a pattern-searching verb on an item file is a search
//! whatever the file count; a bare line-range `sed -n 1,40p` is a read.

use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use regex::Regex;

use super::pattern;

const GLOB_CHARS: [char; 6] = ['*', '?', '[', ']', '{', '}'];

static ITEM_PATH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:^|[\\/])(?:tickets|decisions|inbox|questions|notes)[\\/]"));
static INBOX_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:^|[\\/])inbox[\\/]"));
static ITEM_ID: LazyLock<Regex> = LazyLock::new(|| pattern(&ID_CITE_SRC.replacen(r"\d{1,4}", "[0-9]+", 1)));
static SED_RANGE_SCRIPT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\$?[0-9]*(?:,[+$]?[0-9]+)?[pq]?$"));
static GREP_FAMILY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep|rg|ag|ack|findstr|select-string|sls)$"));
static SCRIPT_FLAG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:-[A-Za-z]*[ef]|--expression|--file|--regexp)(?-u:\b)"));

/// The argument without one quote at either end.
pub(super) fn unquote(arg: &str) -> &str {
    let arg = arg.strip_prefix(['"', '\'']).unwrap_or(arg);
    arg.strip_suffix(['"', '\'']).unwrap_or(arg)
}

pub fn has_glob(arg: &str) -> bool {
    arg.contains(GLOB_CHARS)
}

pub fn is_item_path(arg: &str) -> bool {
    ITEM_PATH.is_match(arg)
}

fn positionals<S: AsRef<str>>(tokens: &[S]) -> Vec<String> {
    tokens.iter().map(AsRef::as_ref).filter(|a| !a.starts_with('-')).map(|a| unquote(a).to_string()).collect()
}

/// The file operands: flags dropped, and the pattern or script of grep, sed or awk is not a file.
pub fn file_operands<S: AsRef<str>>(tool: &str, tokens: &[S]) -> Vec<String> {
    let mut found = positionals(tokens);
    let script_via_flag = tokens.iter().any(|a| SCRIPT_FLAG.is_match(a.as_ref()));
    let takes_script = tool == "sed" || tool == "awk" || GREP_FAMILY.is_match(tool);
    if takes_script && !script_via_flag && !found.is_empty() {
        found.remove(0);
    }
    found
}

/// True when the verb searches by pattern: the grep family, awk, and any sed whose script is not a bare line range.
pub fn is_pattern_search<S: AsRef<str>>(tool: &str, args: &[S], git_grep: bool) -> bool {
    if git_grep || GREP_FAMILY.is_match(tool) || tool == "awk" {
        return true;
    }
    tool == "sed" && !SED_RANGE_SCRIPT.is_match(positionals(args).first().map_or("", String::as_str))
}

/// The `q` call that replaces a search of the item at `path`: show by id, the inbox listing, else `None`.
pub fn item_equivalent(path: &str, q_path: &str) -> Option<String> {
    let path = unquote(path);
    if INBOX_PATH.is_match(path) {
        return Some(format!("node \"{q_path}\" inbox"));
    }
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    ITEM_ID.find(name).map(|id| format!("node \"{q_path}\" show {}", id.as_str()))
}
