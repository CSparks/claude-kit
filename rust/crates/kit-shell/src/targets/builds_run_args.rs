//! The whole surface of a `builds --run` launcher call as an ALLOWLIST: nothing the gate cannot read is accepted, and no
//! option is parsed for what it might mean. Every token must be `--run` once with its command, or one of `--out`,
//! `--limit`, `--why`, `--timeout`, `--tool-timeout` once with one value. `--out` names a file the verb writes, so it must
//! resolve under target/ or the temp directory and be a plain literal.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::jspath::{is_absolute, normalize, realpath, resolve, slashed, Style};
use kit_base::Env;
use regex::Regex;

use super::builds_run_usage::{RUN_LIMIT_DEFAULT_S, RUN_LIMIT_MAX_S};
use super::{js_number, pattern};
use crate::js;
use crate::shell_segments::dequoted;
use crate::source_path::is_generated_path;

const RUN: &str = "--run";
const NUMERIC: [&str; 3] = ["limit", "timeout", "tool-timeout"];
const ALLOWED_OUT: &str = "a path under target/ or the session scratchpad (the temp directory)";
const SHOWN_WORD_UNITS: usize = 40;

pub const CWD_REFUSAL: &str = "builds --run with a working-directory option (--cwd) is refused: run it from the project root with paths relative to the root, or put the directory change inside the quoted command (cd <dir> && ...) where the gate reads it.";

static FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--(out|limit|why|timeout|tool-timeout)(?:=((?s:.*)))?$"));
static CWD_OPTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--cwd(?:=|$)"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+(?:\.[0-9]+)?$"));
static UNRESOLVABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^~|[$`()*?\[\]{}<>|;&%!]"));
static SHELL_TMP: LazyLock<Regex> = LazyLock::new(|| pattern(r"^/(?:var/)?tmp(?:/|$)"));
static UNDER_TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)target/"));
static DRIVE_ROOT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z]:/"));

fn surface(why: &str) -> String {
    format!(
        "builds --run takes only --run \"<command>\", --out <file> ({ALLOWED_OUT}), numbers for --limit, --timeout and --tool-timeout, and --why \"<reason>\" for a --limit over {RUN_LIMIT_DEFAULT_S} s; {why}."
    )
}

/// Why a run's --limit and --why do not fit together, or empty.
pub fn limit_problem(limit: Option<&str>, why: Option<&str>) -> String {
    let why = why.unwrap_or("");
    let limit = limit.unwrap_or("");
    let seconds = Some(js_number(limit)).filter(|n| !limit.is_empty() && n.is_finite());
    let Some(seconds) = seconds else {
        return if why.is_empty() { String::new() } else { "--why is only for a --limit above the default".to_string() };
    };
    if seconds > f64::from(RUN_LIMIT_MAX_S) {
        return format!("--limit {limit} is over the {RUN_LIMIT_MAX_S} s ceiling");
    }
    if seconds > f64::from(RUN_LIMIT_DEFAULT_S) && js::trim(why).is_empty() {
        return format!("--limit {limit} raises the {RUN_LIMIT_DEFAULT_S} s default: add --why \"<reason>\" (it is recorded on the run)");
    }
    String::new()
}

fn temp_roots(env: &Env) -> Vec<String> {
    let temp = env.temp_dir();
    let mut roots = vec![temp.clone()];
    roots.extend(realpath(&temp));
    roots
        .iter()
        .map(|root| {
            let root = slashed(root).to_lowercase();
            root.strip_suffix('/').unwrap_or(&root).to_string()
        })
        .collect()
}

// A relative value must stay under a target/ directory; an absolute one must be under target/ or the temp directory. The
// temp directory is no allowance for a relative value (a checkout may sit under it).
fn out_problem(value: &str, cwd: &str, env: &Env) -> String {
    let style = Style::native();
    if value.is_empty() || UNRESOLVABLE.is_match(value) {
        let shown = if value.is_empty() { "(empty)" } else { value };
        return format!("--out {shown} cannot be resolved statically");
    }
    let text = slashed(value);
    let absolute = is_absolute(style, &text) || DRIVE_ROOT.is_match(&text);
    let path = slashed(&resolve(style, cwd, &[&text]));
    let under_target = UNDER_TARGET.is_match(&path) && is_generated_path(&path, env);
    let lower = path.to_lowercase();
    let in_temp = absolute && temp_roots(env).iter().any(|root| lower.starts_with(&format!("{root}/")));
    let escapes = !absolute && normalize(Style::Posix, &text).starts_with("../");
    if !escapes && (under_target || in_temp) {
        return String::new();
    }
    let shell_tmp = if SHELL_TMP.is_match(&text) { "; /tmp is not the session scratchpad: use --out target/<file>" } else { "" };
    format!("--out {value} is not {ALLOWED_OUT}{shell_tmp}")
}

/// The text cut to the first UTF-16 units, with an ellipsis when something was cut.
fn shown(word: &str) -> String {
    let units = js::units(word);
    if units.len() <= SHOWN_WORD_UNITS {
        return word.to_string();
    }
    format!("{}...", js::string(&units[..SHOWN_WORD_UNITS]))
}

fn unquoted(token: &str) -> String {
    dequoted(token).replace(['"', '\''], "")
}

/// Why the call is refused, or empty. `tokens` are the call's quote-aware tokens, `builds` first; `cwd` is the directory
/// the call runs in.
pub fn launcher_problem<S: AsRef<str>>(tokens: &[S], cwd: &str, env: &Env) -> String {
    let mut seen: HashSet<String> = HashSet::new();
    let mut values: HashMap<String, String> = HashMap::new();
    let mut i = 1;
    while i < tokens.len() {
        let word = unquoted(tokens[i].as_ref());
        if CWD_OPTION.is_match(&word) {
            return CWD_REFUSAL.to_string();
        }
        if word == RUN {
            if seen.contains(RUN) || i + 1 >= tokens.len() {
                return surface("--run needs exactly one command");
            }
            seen.insert(RUN.to_string());
            i += 2;
            continue;
        }
        let Some(flag) = FLAG.captures(&word) else {
            return surface(&format!("{} is not one of them", shown(&word)));
        };
        let name = flag[1].to_string();
        let inline = flag.get(2).map(|m| m.as_str().to_string());
        if !seen.insert(name.clone()) {
            return surface(&format!("--{name} is given twice"));
        }
        let separate = inline.is_none();
        let raw = inline.or_else(|| tokens.get(i + 1).map(|t| dequoted(t.as_ref())));
        let Some(raw) = raw.filter(|raw| !(separate && raw.starts_with("--"))) else {
            return surface(&format!("--{name} has no value"));
        };
        if separate {
            i += 1;
        }
        let value = js::trim(&raw).to_string();
        if NUMERIC.contains(&name.as_str()) && !NUMBER.is_match(&value) {
            return surface(&format!("--{name} {value} is not a number"));
        }
        if name == "out" {
            let problem = out_problem(&value, cwd, env);
            if !problem.is_empty() {
                return surface(&problem);
            }
        }
        values.insert(name, value);
        i += 1;
    }
    if !seen.contains(RUN) {
        return surface("--run is missing");
    }
    let limit = limit_problem(values.get("limit").map(String::as_str), values.get("why").map(String::as_str));
    if limit.is_empty() { limit } else { surface(&limit) }
}
