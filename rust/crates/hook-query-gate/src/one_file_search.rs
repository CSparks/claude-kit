//! A pattern search or a line-range read of one named file with a shell text tool (hooks/lib/one-file-search.mjs):
//! which calls are one. The refusal texts are in `one_file_messages`.

use std::sync::LazyLock;

use kit_base::Env;
use kit_shell::judges::search_outside::targets_outside_repos;
use kit_shell::judges::search_targets::{grep_targets_only_files, is_concrete_file, search_paths, targets_only_files};
use kit_shell::judges::store_search::file_operands;
use regex::Regex;

use crate::awk_program::{awk_args, awk_regex};
use crate::index_answerable::quote;
use crate::pipe_tree_search::targets_only_scratch;
use crate::registry_target::registry_file_target;
use crate::text::{pattern, positionals, unquote};

static GREP: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep|rg|ag|ack)$"));
static PLAIN_GREP: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep)$"));
static SED_QUIET: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*n[A-Za-z]*$|^--(?:quiet|silent)$"));
static SED_IN_PLACE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*i|^--in-place"));
static SED_SCRIPT_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*[ef]$|^--(?:expression|file)(?-u:\b)"));
static ADDRESS_PATTERN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[{S}]*/((?:[^/\\]|\\{DOT})+)/"));
static PS_PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^-(?:literal)?path$"));
static PS_PATTERN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^-pattern$"));
static COUNT_ARG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+$"));
static FOLLOW_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*[fF]|^--follow(?-u:\b)"));
pub static FINISHED_LOG_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\\/])target[\\/]broker[\\/]finished\.log$"));
pub static LOG_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.(?:log|txt|out|err)$|(?:^|[\\/])target[\\/]"));
static FILE_READER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:cat|head|tail|type|get-content|gc)$"));
static LINE_READER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:head|tail)$"));
/// An awk program that only selects lines by number and prints them.
static AWK_LINE_READ: LazyLock<Regex> = LazyLock::new(|| {
    let test = r"F?NR[{S}]*(?:==|>=|<=|>|<)[{S}]*[0-9]+";
    let print = r#"\{[{S}]*print(?:[{S}]+(?:\$0|F?NR|"[^"]*"|,|[{S}])*)?[{S}]*;?[{S}]*\}"#;
    pattern(&format!(r"^[{{S}}]*{test}(?:[{{S}}]*(?:&&|\|\|)[{{S}}]*{test})*[{{S}}]*(?:{print})?[{{S}}]*$"))
});

/// The one-file search or read a call is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<String>,
    pub pattern: Option<String>,
    pub regex: bool,
    /// The program a refusal pipes the producer's output into, for an awk search.
    pub filter: Option<String>,
}

impl Found {
    fn read(files: Vec<String>) -> Found {
        Found { files, ..Found::default() }
    }
}

fn sed_address_search(argv: &[String], cwd: &str) -> Option<Found> {
    let flag = |re: &Regex| argv.iter().filter(|a| a.starts_with('-')).any(|a| re.is_match(a));
    if !flag(&SED_QUIET) || flag(&SED_IN_PLACE) || flag(&SED_SCRIPT_FLAG) {
        return None;
    }
    let mut files = positionals(argv);
    let script = if files.is_empty() { String::new() } else { files.remove(0) };
    let address = ADDRESS_PATTERN.captures(&script)?[1].to_string();
    targets_only_files(&files, cwd).then(|| Found { files, pattern: Some(address), regex: true, filter: None })
}

/// Over named files an awk searches when a pattern selects lines by a regex; over a saved log any program does.
fn awk_search(argv: &[String], cwd: &str) -> Option<Found> {
    let parsed = awk_args(argv).filter(|p| targets_only_files(&p.files, cwd))?;
    let selected = awk_regex(&parsed.program);
    let filter = Some(format!("awk {}", quote(&parsed.program)));
    if selected.is_none() && !parsed.files.iter().any(|f| LOG_FILE.is_match(f)) {
        return None;
    }
    Some(Found { files: parsed.files, regex: selected.is_some(), pattern: selected, filter })
}

/// The word after the first flag `name` matches, None when there is no such flag.
fn flag_value(argv: &[String], name: &Regex) -> Option<String> {
    let at = argv.iter().position(|a| name.is_match(a))?;
    Some(argv.get(at + 1).map(|a| unquote(a).to_string()).unwrap_or_default())
}

fn first_word(argv: &[String]) -> String {
    argv.first().map(|a| unquote(a).to_string()).unwrap_or_default()
}

fn select_string(argv: &[String], named: &str, by_flag: &str, cwd: &str) -> Option<Found> {
    let named: Vec<String> = named.split(',').map(|a| unquote(a).to_string()).filter(|a| !a.is_empty()).collect();
    let words = positionals(argv);
    let files = if named.is_empty() { words.iter().skip(usize::from(by_flag.is_empty())).cloned().collect() } else { named };
    let searched = [by_flag, words.first().map_or("", String::as_str)].into_iter().find(|p| !p.is_empty()).map(str::to_string);
    targets_only_files(&files, cwd).then(|| Found { files, pattern: searched, regex: true, filter: None })
}

/// The JavaScript takes the first word for the value of a flag that is absent, so `Select-String foo src/a.ts` names no
/// file there. That reading stands where it finds a file, and the call with its flags read as written is judged besides.
fn powershell_search(argv: &[String], cwd: &str) -> Option<Found> {
    let first = first_word(argv);
    let (named, by_flag) = (flag_value(argv, &PS_PATH), flag_value(argv, &PS_PATTERN));
    let as_javascript = select_string(argv, named.as_deref().unwrap_or(&first), by_flag.as_deref().unwrap_or(&first), cwd);
    as_javascript.or_else(|| {
        // Read as written, the word after `-Pattern` is the pattern and no file.
        let mut words = argv.to_vec();
        if let Some(value) = argv.iter().position(|a| PS_PATTERN.is_match(a)).map(|flag| flag + 1).filter(|&at| at < argv.len()) {
            words.remove(value);
        }
        select_string(&words, named.as_deref().unwrap_or(""), by_flag.as_deref().unwrap_or(""), cwd)
    })
}

pub fn one_file_search(tool: &str, argv: &[String], git: bool, cwd: &str) -> Option<Found> {
    if GREP.is_match(tool) || git {
        let files = search_paths(argv, git);
        let named = if PLAIN_GREP.is_match(tool) && !git {
            grep_targets_only_files(&files, argv, cwd)
        } else {
            targets_only_files(&files, cwd)
        };
        return named.then(|| Found::read(files));
    }
    match tool {
        "sed" => sed_address_search(argv, cwd),
        "awk" => awk_search(argv, cwd),
        "select-string" | "sls" => powershell_search(argv, cwd),
        _ => None,
    }
}

/// A follow of the runner's end-of-run log: a stream has no past to search.
fn follows_finished_log(tool: &str, argv: &[String], file: &str) -> bool {
    tool == "tail" && argv.iter().any(|a| FOLLOW_FLAG.is_match(a)) && FINISHED_LOG_FILE.is_match(file)
}

fn operands_without_counts(tool: &str, argv: &[String]) -> Vec<String> {
    file_operands(tool, argv).into_iter().filter(|a| !COUNT_ARG.is_match(a)).collect()
}

/// The one named file a cat, head, tail, type or sed range reads.
pub fn fed_file(tool: &str, argv: &[String], cwd: &str) -> Option<String> {
    if !FILE_READER.is_match(tool) && tool != "sed" {
        return None;
    }
    let mut operands = operands_without_counts(tool, argv);
    if operands.len() != 1 || !is_concrete_file(&operands[0], cwd) {
        return None;
    }
    operands.pop().filter(|file| !follows_finished_log(tool, argv, file))
}

fn awk_line_read(argv: &[String], cwd: &str) -> Option<Found> {
    let parsed = awk_args(argv)?;
    (AWK_LINE_READ.is_match(&parsed.program) && parsed.files.len() == 1 && is_concrete_file(&parsed.files[0], cwd))
        .then(|| Found::read(parsed.files))
}

/// A head, a tail that does not follow, a quiet `sed -n` or an awk line selection of one named file.
pub fn reads_one_file(tool: &str, argv: &[String], cwd: &str) -> Option<Found> {
    if tool == "awk" {
        return awk_line_read(argv, cwd);
    }
    let flag = |re: &Regex| argv.iter().filter(|a| a.starts_with('-')).any(|a| re.is_match(a));
    if tool == "sed" && (!flag(&SED_QUIET) || flag(&SED_IN_PLACE) || flag(&SED_SCRIPT_FLAG)) {
        return None;
    }
    if (tool != "sed" && !LINE_READER.is_match(tool)) || (tool == "tail" && flag(&FOLLOW_FLAG)) {
        return None;
    }
    fed_file(tool, argv, cwd).map(|file| Found::read(vec![file]))
}

fn with_file(argv: &[String], file: &str) -> Vec<String> {
    argv.iter().cloned().chain([file.to_string()]).collect()
}

/// The line read of the file the previous segment fed, by a reader with no file of its own.
pub fn fed_read(tool: &str, argv: &[String], file: &str, cwd: &str) -> Option<Found> {
    let operandless = match tool {
        "awk" => awk_args(argv).is_some_and(|p| p.files.is_empty()),
        "sed" => positionals(argv).len() == 1,
        _ => LINE_READER.is_match(tool) && operands_without_counts(tool, argv).is_empty(),
    };
    if operandless { reads_one_file(tool, &with_file(argv, file), cwd) } else { None }
}

/// The search with no file operand that filters the file the previous segment fed.
pub fn fed_search(tool: &str, argv: &[String], file: &str, cwd: &str) -> Option<Found> {
    if GREP.is_match(tool) {
        return search_paths(argv, false).is_empty().then(|| Found::read(vec![file.to_string()]));
    }
    let words = positionals(argv);
    match tool {
        "sed" if words.len() == 1 => sed_address_search(&with_file(argv, file), cwd),
        "awk" if awk_args(argv).is_some_and(|p| p.files.is_empty()) => awk_search(&with_file(argv, file), cwd),
        "select-string" | "sls" if !argv.iter().any(|a| PS_PATH.is_match(a)) && words.len() <= 1 => {
            let by_flag = flag_value(argv, &PS_PATTERN).unwrap_or_else(|| first_word(argv));
            let searched = [by_flag, words.into_iter().next().unwrap_or_default()].into_iter().find(|p| !p.is_empty());
            Some(Found { files: vec![file.to_string()], pattern: searched, regex: true, filter: None })
        }
        _ => None,
    }
}

/// Session scratch and files outside every adopted repo, never a dependency file.
pub fn exempt_files(files: &[String], root: &str, cwd: &str, env: &Env) -> bool {
    if registry_file_target(&files.join(" ")).is_some() {
        return false;
    }
    targets_only_scratch(files) || targets_outside_repos(files, root, cwd, env)
}
