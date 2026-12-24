//! A search whose file operand is a shell loop variable ranged over a glob or a file list
//! (hooks/lib/loop-search.mjs): a tree search, one grep per file.

use std::sync::LazyLock;

use kit_shell::js;
use kit_shell::judges::store_search::file_operands;
use kit_store::agent_gate_guide::use_tree;
use regex::Regex;

use crate::index_answerable::{path_arg, quote};
use crate::text::{base_name, json, pattern, trunc, unquote};

static FOR_HEAD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)^for[{S}]+([A-Za-z_][0-9A-Za-z_]*)[{S}]+in[{S}]+(.+)$"));
static WHILE_READ: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:while[{S}]+)?(?:IFS=[^{S}]*[{S}]+)?read[{S}]+(?:-[0-9A-Za-z_]+[{S}]+)*([A-Za-z_][0-9A-Za-z_]*)[{S}]*$")
});
static LISTER_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:ls|dir|find|fd|tree|git|get-childitem|gci)$"));
static LISTING: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:\$\(|`)[{S}]*(?:ls|dir|find|fd|tree|git[{S}]+ls-files|rg[{S}]+--files)(?-u:\b)"));
static FILE_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"[*?\[\]{}]|[\\/]|\.[A-Za-z][A-Za-z0-9]{0,5}$"));
static SED_QUIET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*n"));
static SED_IN_PLACE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*i|^--in-place"));

const GLOB_CHARS: [char; 4] = ['*', '?', '[', '{'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loop {
    pub name: String,
    pub list: String,
}

fn names_files(list: &str) -> bool {
    LISTING.is_match(list) || js::split_space(list).map(unquote).any(|w| FILE_WORD.is_match(w))
}

/// `for NAME in <list>`, or `read NAME` fed by the lister `previous`, when the list names files.
pub fn loop_file_variable(text: &str, previous: &str) -> Option<Loop> {
    let body = js::trim(text);
    if let Some(found) = FOR_HEAD.captures(body) {
        return names_files(&found[2]).then(|| Loop { name: found[1].to_string(), list: js::trim(&found[2]).to_string() });
    }
    let reading = WHILE_READ.captures(body)?;
    let lister: Vec<&str> = js::split_space(previous).collect();
    let list = lister.join(" ");
    let first = base_name(lister.first().copied().unwrap_or(""));
    (LISTER_WORD.is_match(&first) && names_files(&list)).then(|| Loop { name: reading[1].to_string(), list })
}

/// The loop whose variable is an operand of this search.
pub fn looped_search<'a>(tool: &str, argv: &[String], loops: &'a [Loop]) -> Option<&'a Loop> {
    if loops.is_empty() {
        return None;
    }
    let flag = |re: &Regex| argv.iter().filter(|a| a.starts_with('-')).any(|a| re.is_match(a));
    if tool == "sed" && (!flag(&SED_QUIET) || flag(&SED_IN_PLACE)) {
        return None;
    }
    let operands = file_operands(tool, argv);
    loops.iter().find(|l| {
        let (plain, braced) = (format!("${}", l.name), format!("${{{}}}", l.name));
        operands.iter().any(|o| unquote(o) == plain || unquote(o) == braced)
    })
}

/// The directory and the file glob the list ranges over.
fn scope_of(list: &str) -> (String, String) {
    let word = js::split_space(list).map(unquote).find(|w| w.contains(['\\', '/']) || w.contains(GLOB_CHARS)).unwrap_or(".");
    let head = &word[..word.find(GLOB_CHARS).unwrap_or(word.len())];
    let dir = head.rfind('/').map(|slash| &head[..slash]).filter(|d| !d.is_empty()).unwrap_or(".");
    (dir.to_string(), word[word.rfind('/').map_or(0, |slash| slash + 1)..].to_string())
}

pub fn loop_search_msg(command: &str, found: &Loop, searched: Option<&str>, q: &str) -> String {
    let (dir, glob) = scope_of(&found.list);
    let searched = searched.filter(|s| !s.is_empty());
    let text = searched.map_or_else(|| "<text>".to_string(), quote);
    let exact = format!("node \"{q}\" code {text} --path {}", path_arg(&dir));
    [
        String::new(),
        format!(
            "BLOCKED: a search of every file a shell loop ranges over (for {name} in {list}; the search names ${name}).",
            name = found.name,
            list = trunc(&found.list)
        ),
        format!("  {}", trunc(command)),
        String::new(),
        use_tree(Some(&exact), q),
        format!(
            "  or the Grep tool: pattern {}, path {}, glob {}, output_mode \"content\" (\"count\" for grep -c, \"files_with_matches\" for -l)",
            json(searched.unwrap_or("<pattern>")),
            json(&dir),
            json(&glob)
        ),
        String::new(),
        "One call searches the whole set, ranked and compact; a per-file count is `q code <text> --path <dir> -c`.".to_string(),
        "Still allowed: a loop over values that are no files (for n in 1 2 3), and a loop filtering a command's own output.".to_string(),
        "If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).".to_string(),
        String::new(),
    ]
    .join("\n")
}
