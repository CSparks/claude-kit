//! Whether a shell command runs a kit hook entry point (hooks/lib/hook-entries.mjs, KIT-T1357). A hook takes its stdin
//! as the harness's payload, so an agent that feeds one acts with the harness's authority.
//!
//! The entry names are those of the wiring table and the launchers. A heredoc is cut when node or python reads it, or
//! when it writes script files (`heredocs`); a body that runs an entry refuses, and so does a heredoc left in.

use std::io::ErrorKind;
use std::sync::LazyLock;

use hook_core::wiring::wired;
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_shell::lead_command_walk::{command_runs, MAX_NESTING};
use kit_shell::shell_segments::{segments, shell_of_tool, shell_tokens, unquote_spans, Segment};
use regex::Regex;

use crate::heredocs::without_plain_heredocs;
use crate::release_match::{command_word, only_prints, tokens_of};

const LAUNCHERS: [&str; 3] = ["compat-run.mjs", "compat-core.mjs", "shell-checks.mjs"];
const RUNTIMES: [&str; 3] = ["node", "bun", "deno"];
const CODE_FLAGS: [&str; 4] = ["-e", "--eval", "-p", "--print"];
const MODULE_FLAGS: [&str; 4] = ["-r", "--require", "--import", "--loader"];
const KIT_TOOLS: [&str; 7] = ["t", "cap", "rem", "q", "asked", "code-graph", "gate-strictness"];
const READERS: [&str; 18] = [
    "grep", "egrep", "fgrep", "rg", "ag", "ack", "cat", "less", "more", "head", "tail", "wc", "ls", "stat", "file", "diff",
    "cmp", "cut",
];
const SCRIPT_READ_MAX_BYTES: u64 = 1 << 20;

/// Every script the wiring launches, plus the launchers.
static ENTRIES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut names: Vec<String> = LAUNCHERS.iter().map(|n| n.to_string()).collect();
    for hook in wired() {
        let name = format!("{}.mjs", hook.hook);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
});

pub fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

pub static SCRIPT_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.[cm]?js$"));
pub static TEST_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.test\.[cm]?js$"));
pub static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_]\w*="));
static HOOKS_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)hooks/([a-z0-9-]+\.mjs)"));
static COMMAND_EXTENSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.(?:exe|cmd)$"));
static NODE_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^node(?:\.exe)?$"));
static PLAIN_MJS_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[\w./\\:-]+\.mjs$"));
static STARTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)(?:spawnSync|spawn|execFileSync|execFile|execSync|fork)(?-u:\b)\s*(\(?)"));
/// The modules and objects whose functions start a program.
static STARTS_PROGRAMS: LazyLock<Regex> = LazyLock::new(|| pattern(r"child_process|(?-u:\b)(?:cluster|Bun|Deno)(?-u:\b)"));
static TEST_HARNESS: LazyLock<Regex> = LazyLock::new(|| pattern(r#"test-harness(?:\.mjs)?['"]"#));
static SCRATCH_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:^|[\\/])(?:target|scratchpad|tmp|temp)[\\/]"));
static HOOKS_FOLDER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?-u:\b)hooks(?-u:\b)"));
static IMPORT_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)(?:import|require)(?-u:\b)"));

fn is_entry(name: &str) -> bool {
    ENTRIES.iter().any(|entry| entry == name)
}

/// Both readings of a backslash: a Windows path separator, and a shell escape that vanishes.
fn readings(token: &str) -> [String; 2] {
    let word = unquote_spans(token).replace(['"', '\'', '`', '^'], "");
    [word.replace('\\', "/"), word.replace('\\', "")]
}

fn is_runtime(token: &str) -> bool {
    readings(token).iter().any(|v| {
        let base = v.rsplit('/').next().unwrap_or("");
        RUNTIMES.contains(&COMMAND_EXTENSION.replace(base, "").to_lowercase().as_str())
    })
}

/// A bare entry name, or a path whose folder is `hooks/`.
fn named(token: &str) -> bool {
    readings(token).iter().any(|v| {
        let lower = v.to_lowercase();
        let mut parts = lower.rsplit('/');
        is_entry(parts.next().unwrap_or("")) && parts.next().is_none_or(|folder| folder == "hooks")
    })
}

fn code_names(token: &str) -> bool {
    readings(token).iter().any(|v| HOOKS_PATH.captures_iter(&v.to_lowercase()).any(|m| is_entry(&m[1])))
}

/// The script a runtime word runs: its first non-flag argument, or the module or code a flag hands it.
fn runtime_runs(tokens: &[String], at: usize) -> bool {
    let word = |j: usize| tokens.get(j).map_or("", String::as_str);
    let mut j = at + 1;
    while j < tokens.len() {
        let arg = unquote_spans(&tokens[j]);
        if CODE_FLAGS.contains(&arg.as_str()) {
            return code_names(word(j + 1));
        }
        if MODULE_FLAGS.contains(&arg.as_str()) {
            if named(word(j + 1)) {
                return true;
            }
            j += 2;
            continue;
        }
        if !arg.starts_with('-') {
            return named(&tokens[j]);
        }
        j += 1;
    }
    false
}

fn runs(tokens: &[String], shell: &str, depth: usize) -> bool {
    let Some(first) = tokens.first() else { return false };
    named(first)
        || tokens.iter().any(|t| {
            let plain = unquote_spans(t);
            depth < MAX_NESTING && plain.contains(char::is_whitespace) && line_runs(&plain, shell, depth + 1, false)
        })
        || tokens.iter().enumerate().any(|(i, t)| is_runtime(t) && runtime_runs(tokens, i))
}

/// `node --check <one .mjs path>` and nothing else: node parses the file and runs none of it (KIT-T1613).
fn parse_only(parts: &[Segment]) -> bool {
    let [only] = parts else { return false };
    let tokens = shell_tokens(&only.text);
    matches!(tokens.as_slice(), [node, flag, path]
        if NODE_WORD.is_match(node) && flag == "--check" && PLAIN_MJS_PATH.is_match(&unquote_spans(path)))
}

/// The words of a kit verb whose output goes nowhere or only to readers, its quoted arguments dropped: the verb stores
/// that text and never runs it.
fn without_prose(parts: &[Segment], index: usize, shell: &str, tokens: Vec<String>) -> Vec<String> {
    let lead = tokens.iter().position(|t| !ASSIGNMENT.is_match(t));
    let Some(lead) = lead.filter(|&i| KIT_TOOLS.contains(&tokens[i].to_lowercase().as_str())) else { return tokens };
    let read = parts[index + 1..]
        .iter()
        .take_while(|p| p.after == "|")
        .all(|p| READERS.contains(&command_word(&shell_tokens(&p.text)).as_str()));
    if shell == "powershell" || !read {
        return tokens;
    }
    tokens.into_iter().enumerate().filter(|(i, t)| *i <= lead || !t.contains(['"', '\''])).map(|(_, t)| t).collect()
}

/// Each segment of `text`, then the command texts it runs.
fn line_runs(text: &str, shell: &str, depth: usize, top: bool) -> bool {
    let parsed = segments(text, shell);
    if parsed.ambiguous() {
        // A command word glued to a quote or a substitution opener reads as the word.
        let words: Vec<String> =
            text.split_whitespace().map(|w| w.trim_start_matches(['"', '\'', '$', '(', '<', '>', '`']).to_string()).collect();
        return runs(&words, shell, depth);
    }
    if only_prints(&parsed.parts, shell) || (top && parse_only(&parsed.parts)) {
        return false;
    }
    parsed.parts.iter().enumerate().any(|(i, segment)| {
        let tokens = without_prose(&parsed.parts, i, shell, tokens_of(&segment.text, shell));
        runs(&tokens, shell, depth)
            || (depth < MAX_NESTING
                && command_runs(&segment.text, shell).iter().any(|run| line_runs(&run.text, run.shell, depth + 1, false)))
    })
}

fn entry_literal(source: &str) -> bool {
    let quote = |c: char| matches!(c, '\'' | '"' | '`' | '/' | '\\');
    ENTRIES.iter().any(|name| {
        source.match_indices(name.as_str()).any(|(at, _)| {
            source[..at].chars().next_back().is_some_and(quote) && source[at + name.len()..].chars().next().is_some_and(quote)
        })
    })
}

/// Whether a script's source can start a program: it calls a starter and takes it from somewhere, by the name of a
/// module that has one or by naming the function without calling it, as an import does. A call alone is another
/// language's text (`scope.spawn(`) in a string.
fn starts_programs(source: &str) -> bool {
    let mut uses = STARTER.captures_iter(source).map(|found| found[1].is_empty()).collect::<Vec<bool>>();
    uses.sort_unstable();
    let (called, named) = (uses.first() == Some(&false), uses.last() == Some(&true));
    TEST_HARNESS.is_match(source) || (called && (named || STARTS_PROGRAMS.is_match(source)))
}

/// A heredoc body that reaches an entry the way a script does, or is itself a command line running one.
pub fn body_runs_entry(body: &str, shell: &str) -> bool {
    (HOOKS_FOLDER.is_match(body)
        && ((starts_programs(body) && entry_literal(body))
            || (IMPORT_WORD.is_match(body) && HOOKS_PATH.captures_iter(body).any(|m| is_entry(&m[1])))))
        || line_runs(body, shell, 0, false)
}

/// Whether the command runs a hook entry. A part the reader cannot make out is not one.
pub fn hook_run(command: &str, tool: &str) -> bool {
    let shell = shell_of_tool(tool);
    let stripped = without_plain_heredocs(command, shell);
    stripped.hooked || line_runs(&stripped.text, shell, 0, true)
}

/// The script files a line hands a runtime, test files left out.
fn scripts_run(command: &str, shell: &str) -> Vec<String> {
    let parsed = segments(command, shell);
    if parsed.ambiguous() {
        return Vec::new();
    }
    parsed
        .parts
        .iter()
        .filter_map(|segment| {
            let tokens = shell_tokens(&segment.text);
            let at = tokens.iter().position(|t| is_runtime(t))?;
            let script = tokens[at + 1..].iter().map(|t| unquote_spans(t)).find(|t| !t.starts_with('-'))?;
            (SCRIPT_FILE.is_match(&script) && !TEST_FILE.is_match(&script)).then_some(script)
        })
        .collect()
}

/// The scratch script a line runs whose own source spawns a kit hook entry point. A script that is not there, or is longer
/// than any scratch script, is not judged; one that is there and cannot be read counts as one.
pub fn spawns_entry(command: &str, tool: &str, cwd: &str) -> Option<String> {
    scripts_run(command, shell_of_tool(tool)).into_iter().find(|script| {
        let path = jspath::resolve(Style::native(), cwd, &[script]);
        if !SCRATCH_PATH.is_match(&path) {
            return false;
        }
        match local_files::metadata(&path) {
            Ok(found) if !found.is_file() || found.len() > SCRIPT_READ_MAX_BYTES => return false,
            Err(why) if why.kind() == ErrorKind::NotFound => return false,
            _ => {}
        }
        local_files::read(&path).map_or(true, |bytes| {
            let source = String::from_utf8_lossy(&bytes);
            starts_programs(&source) && HOOKS_FOLDER.is_match(&source) && entry_literal(&source)
        })
    })
}

/// The entry file the command names, for its test file's name in the block.
pub fn entry_named(command: &str) -> Option<&'static str> {
    ENTRIES.iter().map(String::as_str).find(|name| {
        command.match_indices(name).any(|(at, _)| {
            let before = command[..at].chars().next_back();
            let after = command[at + name.len()..].chars().next();
            before.is_none_or(|c| c.is_whitespace() || matches!(c, '\\' | '/' | '"' | '\''))
                && after.is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
        })
    })
}
