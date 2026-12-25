//! The line-keyed code checks: rot markers, history comments (hooks/lib/dead-code-trace.mjs), magic numbers
//! (hooks/lib/pre-write-numbers.mjs) and SQL shapes.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_shell::source_path::SOURCE_EXT;
use regex::Regex;

use crate::report::Finding;

pub const MAX_SHOWN: usize = 5;
const MAX_SQL: usize = 3;
const MAGIC_RULE: &str = "allowed bare: 0, 1, 2 and their signed or float spellings (-1, 2.0, 1.0f)";
/// Source files whose numbers are not judged: a native linter covers them, or their literals are idiomatic.
const LITERAL_EXEMPT: [&str; 10] = ["rs", "py", "go", "sh", "bash", "zsh", "ps1", "psm1", "bat", "cmd"];

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

fn fancy(pattern: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(pattern).expect("a fixed pattern")
}

// claude-kit-ignore-start all
static TODO: LazyLock<Regex> = LazyLock::new(|| rx(r"(?-u:\b)(TODO|FIXME|XXX|HACK)(?-u:\b)"));
static SELECT_STAR: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)select\s+\*\s+from"));
static BUILT_SQL: LazyLock<Regex> = LazyLock::new(|| {
    rx(r#"(f"[^"]*(?-u:\b)(SELECT|INSERT|UPDATE|DELETE)(?-u:\b)|`[^`]*\$\{[^}]+\}[^`]*(?-u:\b)(SELECT|INSERT|UPDATE|DELETE)(?-u:\b))"#)
});
// claude-kit-ignore-end
static TRACE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^\s*(//|#|--)\s*(removed|was:|deprecated:|old:|previously:)"));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*(//|#|--)\s*(.*?)\s*$"));
static TRACE_COLON: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*removed\s*:"));
static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| rx(r"[^A-Za-z0-9_.](-?)(0[xX][0-9a-fA-F_]+|0[bB][01_]+|[0-9][0-9_]*(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?)"));
static TRIVIAL: LazyLock<Regex> = LazyLock::new(|| rx(r"^[012](?:\.0+)?$"));
static NAMED_VALUE: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| fancy(r"([A-Za-z_$][A-Za-z0-9_$.\])]*\s*(?<![=!<>])[:=](?!=)\s*)(?:-?\.?[0-9][A-Za-z0-9_.]*|\[[\s0-9.,_-]*\])"));
static URL_PATH: LazyLock<fancy_regex::Regex> = LazyLock::new(|| fancy(r"(?<![A-Za-z0-9_)\]])/[A-Za-z0-9_.~-]*[0-9][A-Za-z0-9_.~-]*(?:/[A-Za-z0-9_.~-]*)*"));
static CSS_UNIT: LazyLock<Regex> = LazyLock::new(|| rx(r"[0-9]+(px|em|rem)"));
static DECLARATION: LazyLock<Regex> = LazyLock::new(|| rx(r"(?-u:\b)(?:const|constexpr|let|var|final|enum|static|readonly)\s+[A-Za-z_$\[{]"));
static DEFINE: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*#define(?-u:\b)"));
static DATA_ROW: LazyLock<Regex> = LazyLock::new(|| rx(r"^[\s0-9.,;\[\]{}()-]+$"));
static RADIX: LazyLock<Regex> = LazyLock::new(|| rx(r"(?-u:\b)(parseInt|toString)\s*\([^)]*[0-9]+\s*\)"));
static TEST_PATH: LazyLock<Regex> = LazyLock::new(|| rx(r"(\.test\.|\.spec\.|/__tests__/|/tests?/)"));
static MIGRATION: LazyLock<Regex> = LazyLock::new(|| rx(r"/(migrations|alembic/versions)/"));

fn is_dead_code_trace(lines: &[&str], i: usize) -> bool {
    let Some(found) = TRACE.captures(lines[i]) else { return false };
    let marker = &found[1];
    let after = lines[i].find(marker).map_or("", |at| &lines[i][at + marker.len()..]);
    if &found[2] != "removed" || TRACE_COLON.is_match(after) {
        return true;
    }
    let above = i.checked_sub(1).and_then(|k| COMMENT.captures(lines[k]));
    // A lowercase trace word that finishes the sentence of the comment line above is description, not history.
    !above.is_some_and(|above| &above[1] == marker && !above[2].is_empty() && !above[2].ends_with(['.', '!', '?', ':', ';', ')']))
}

fn first_magic_literal(code: &str) -> bool {
    LITERAL.captures_iter(code).any(|found| !TRIVIAL.is_match(&found[2].replace('_', "")))
}

/// Numbers are judged in source code only: not in a text, data or extension-less file, and not where literals are
/// idiomatic (tests, migrations, shell and natively linted languages).
pub fn judges_numbers(norm: &str, ext: &str) -> bool {
    SOURCE_EXT.split('|').any(|e| e == ext) && !LITERAL_EXEMPT.contains(&ext) && !TEST_PATH.is_match(norm) && !MIGRATION.is_match(norm)
}

/// The lines of one edit, and which of them a check id skips.
pub struct Lines<'a> {
    pub lines: Vec<&'a str>,
    pub skip_file: &'a dyn Fn(&str) -> bool,
    pub skip_line: &'a dyn Fn(&str, usize) -> bool,
}

impl Lines<'_> {
    fn pick(&self, id: &str, cap: usize, matches: impl Fn(usize) -> bool) -> String {
        if (self.skip_file)(id) {
            return String::new();
        }
        (0..self.lines.len())
            .filter(|&i| matches(i) && !(self.skip_line)(id, i + 1))
            .take(cap)
            .map(|i| format!("{}: {}", i + 1, jstext::trim(self.lines[i])))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `code` is the lines with strings and comments blanked; `None` when numbers are not judged.
    pub fn check(&self, code: Option<&str>, violations: &mut Vec<Finding>, warnings: &mut Vec<Finding>) {
        let add = |list: &mut Vec<Finding>, id: &'static str, title: String, hits: String| {
            if !hits.is_empty() {
                list.push(Finding::new(id, format!("{title}:\n{hits}")));
            }
        };
        let matching = |id: &str, cap, re: &Regex| self.pick(id, cap, |i| re.is_match(self.lines[i]));
        add(violations, "todo-markers", "TODO/FIXME/XXX/HACK markers are not allowed in source".into(), matching("todo-markers", MAX_SHOWN, &TODO)); // claude-kit-ignore todo-markers
        add(violations, "dead-code", "Dead-code trace comments (delete it; git is the record)".into(), self.pick("dead-code", MAX_SHOWN, |i| is_dead_code_trace(&self.lines, i)));
        if let Some(code) = code {
            let code: Vec<&str> = code.split('\n').collect();
            let hits = self.pick("magic-numbers", MAX_SHOWN, |i| {
                let (raw, code) = (self.lines[i], code.get(i).copied().unwrap_or(""));
                if !code.bytes().any(|b| b.is_ascii_digit()) || DECLARATION.is_match(code) || DEFINE.is_match(raw) {
                    return false;
                }
                if DATA_ROW.is_match(raw) || RADIX.is_match(raw) {
                    return false;
                }
                let named = NAMED_VALUE.replace_all(code, "${1}_");
                let pathless = URL_PATH.replace_all(&named, "");
                first_magic_literal(&CSS_UNIT.replace_all(&pathless, ""))
            });
            add(violations, "magic-numbers", format!("Magic numbers ({MAGIC_RULE}). Extract named constants"), hits);
        }
        add(violations, "select-star", "SELECT * detected (enumerate columns)".into(), matching("select-star", MAX_SQL, &SELECT_STAR)); // claude-kit-ignore select-star
        add(warnings, "sql-injection", "POSSIBLE string-built SQL (injection risk — parameterize/review)".into(), matching("sql-injection", MAX_SQL, &BUILT_SQL));
    }
}
