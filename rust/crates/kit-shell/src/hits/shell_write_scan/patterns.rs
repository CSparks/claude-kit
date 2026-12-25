//! The words and patterns the write scan reads commands and inline code with.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;

pub const WRITE_NAMES: &str = "writeFile(?:Sync)?|writeSync|writev(?:Sync)?|appendFile(?:Sync)?|openSync|renameSync|rmSync|rmdirSync|unlinkSync|copyFileSync|cpSync|truncateSync|ftruncateSync|symlinkSync|linkSync|createWriteStream|outputFile|WriteAllText|WriteAllLines|WriteAllBytes";
/// Methods only (`fs.rm(`, `p.unlink()`): a bare word before `(` is as often prose.
pub const WRITE_CALLS: &str = "rename|rm|rmdir|unlink|copyFile|cp|truncate|symlink|link|write_text|write_bytes|touch";

/// Commands that write every path they are given.
pub const WRITING_COMMANDS: &str = "rm|rd|del|erase|ren|rename|rmdir|unlink|tee|touch|truncate|remove-item|rename-item|new-item|set-content|add-content|out-file|clear-content";
pub const DELETE_COMMANDS: &str = "rm|del|erase|unlink|remove-item";
pub const MOVE_COMMANDS: &str = "mv|move-item";
pub const COPY_COMMANDS: &str = "cp|copy|copy-item|install|mv|move-item";
const IN_PLACE_COMMANDS: &str = "sed|perl";

pub fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// True when `word` is one of the `|`-separated commands, in either ASCII case.
pub fn is_one_of(word: &str, commands: &str) -> bool {
    commands.split('|').any(|command| word.eq_ignore_ascii_case(command))
}

static FS_WRITE: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    let python = r"(?-u:\b)(?:os\.(?:remove|unlink|replace|rename|open|rmdir|removedirs|truncate)|shutil\.[A-Za-z0-9_]+)(?-u:\b)";
    let open = format!(r#"(?-u:\b)open[{s}]*\([^)]*['"][rbtU]*[wax+][bt+]*['"]"#);
    pattern(&format!(
        r"(?-u:\b)(?:{WRITE_NAMES})(?-u:\b)|\.(?:{WRITE_CALLS})[{s}]*\(|{python}|(?-u:\b)fs[{s}]*\[|\.promises(?-u:\b)|{open}"
    ))
});

/// The first filesystem write API of node, python or .NET the code calls.
pub fn fs_write(code: &str) -> Option<&str> {
    FS_WRITE.find(code).map(|found| found.as_str())
}

/// Redirections that write no file: fd duplication (`2>&1`, `>&2`) and output sent to the null device.
pub static HARMLESS_REDIRECT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"[0-9]*>&(?:[0-9]+|-)|[0-9]*&?>>?[{}]*/dev/null(?-u:\b)", js::SPACE_CLASS))
});

/// Matched against text lower-cased in ASCII.
static WRITE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?-u:\b)(?:{WRITING_COMMANDS}|{COPY_COMMANDS}|{IN_PLACE_COMMANDS})(?-u:\b)"))
});

/// True when a write tool's name stands in the text.
pub fn has_write_word(text: &str) -> bool {
    WRITE_WORD.is_match(&text.to_ascii_lowercase())
}

/// The first write tool name or `>`, as written.
pub fn write_token(text: &str) -> Option<&str> {
    let word = WRITE_WORD.find(&text.to_ascii_lowercase()).map(|found| found.range());
    match (word, text.find('>')) {
        (Some(range), Some(at)) if at < range.start => Some(&text[at..at + 1]),
        (Some(range), _) => Some(&text[range]),
        (None, at) => at.map(|at| &text[at..at + 1]),
    }
}

/// The whole word `--rm` (a container's flag) names no program, so it is blanked before the search.
pub fn without_remove_container_flag(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, flag) in text.match_indices("--rm") {
        let end = at + flag.len();
        let after_space = text[..at].chars().next_back().is_some_and(js::is_space);
        if after_space && text[end..].chars().next().is_none_or(js::is_space) {
            out.push_str(&text[done..at]);
            out.push(' ');
            done = end;
        }
    }
    out.push_str(&text[done..]);
    out
}
