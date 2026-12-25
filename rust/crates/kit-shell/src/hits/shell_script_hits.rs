//! The writes a shell script file run by bash, sh, zsh, dash or ksh makes, judged from its body like a heredoc body.
//!
//! The script is read from any path outside every adopted repo, and from one inside that is untracked, changed since its
//! commit or under a build-output folder; a committed, unchanged, tracked script stays unjudged. Closed by default: an
//! unread hit stands for arguments that name no script, a script path a variable supplies, a script that cannot be read and
//! a chain of scripts run more than [`MAX_SCRIPT_DEPTH`] deep.

use std::sync::LazyLock;

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root_of_file_checked};
use regex::Regex;

use super::quoted_operands::path_operands;
use super::scan_types::{segment_of, with_from, Ambiguous, Hit, ScanContext, ScanOptions};
use super::script_written_earlier::{ancestry, written_earlier};
use super::shell_invocation::shell_invocation;
use super::shell_write_scan::patterns::{is_one_of, pattern};
use super::shell_write_scan::{scan_all_shell_writes, under_temp};
use super::Word;
use crate::inert::shell_variables::expand_variables;
use crate::js;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::to_path;
use crate::targets::code_fed_hits::unread_hit;

const MAX_SCRIPT_DEPTH: usize = 3;
const SPAN_LENGTH: usize = 80;

static BUILD_OUTPUT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:^|/)(?:node_modules|vendor|\.venv|venv|dist|build|target|out|obj|\.cache|tmp|temp)/")
});

pub fn is_shell_interpreter(name: &str) -> bool {
    is_one_of(name, "bash|sh|zsh|dash|ksh")
}

fn unquoted(word: &str) -> &str {
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    word.strip_suffix(['"', '\'']).unwrap_or(word)
}

fn refuse(ctx: &ScanContext, reason: &str, trigger: &str) -> Vec<Hit> {
    let units = js::units(trigger);
    let unread = Ambiguous {
        reason: reason.to_string(),
        at: 0,
        span: js::string(js::slice(&units, 0, SPAN_LENGTH)),
        trigger: trigger.to_string(),
    };
    vec![unread_hit(ctx.options.policy, &unread)]
}

/// True for a script the repo's own history holds: HEAD has a blob at exactly that path and the file hashes to it,
/// whatever the index flags. A script under a build-output folder is never committed work.
fn committed_script(real: &str, root: &str, ctx: &ScanContext) -> bool {
    let style = Style::native();
    let slashed = |p: &str| p.replace('\\', "/");
    let (path, base) = (slashed(real), slashed(root));
    let base = format!("{}/", base.trim_end_matches('/'));
    let inside = path.get(..base.len()).filter(|head| {
        if ctx.options.env.is_windows() { head.eq_ignore_ascii_case(&base) } else { *head == base }
    });
    let Some(relative) = inside.map(|head| &path[head.len()..]) else { return false };
    if BUILD_OUTPUT.is_match(relative) {
        return false;
    }
    let env = ctx.options.env;
    let root = jspath::resolve(style, root, &[]);
    let listed = git_try(&["ls-files", "-z", "--", &format!(":(literal){relative}")], &root, env);
    if !listed.ok || listed.out != format!("{relative}\0") {
        return false;
    }
    let committed = git_try(&["rev-parse", "--verify", "-q", &format!("HEAD:{relative}")], &root, env);
    let current = git_try(&["hash-object", "--", real], &root, env);
    let (committed_id, current_id) = (js::trim(&committed.out), js::trim(&current.out));
    committed.ok && current.ok && !committed_id.is_empty() && committed_id == current_id
}

enum Script {
    Body(String),
    /// A committed script of an adopted repo.
    Committed,
    Unread,
}

fn read_script_file(path: &str, ctx: &ScanContext) -> Script {
    if let Some(injected) = ctx.options.policy.read_script(path).filter(|body| !body.is_empty()) {
        return Script::Body(injected);
    }
    let env = ctx.options.env;
    let absolute = jspath::resolve(Style::native(), &ctx.options.cwd, &[&to_path(path, env)]);
    let real = jspath::realpath(&absolute).unwrap_or(absolute);
    let root = if under_temp(&real, env) {
        String::new()
    } else {
        match git_root_of_file_checked(&real, env) {
            Ok(root) => root,
            Err(_) => return Script::Unread,
        }
    };
    if adopted(&root) && committed_script(&real, &root, ctx) {
        return Script::Committed;
    }
    std::fs::read(&real)
        .map_or(Script::Unread, |bytes| Script::Body(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The script operand with the variables the command assigns as one literal expanded, quoted or not.
fn script_path(script: &str, arg_text: &str, ctx: &ScanContext) -> String {
    if !script.contains('$') {
        return script.to_string();
    }
    let shell = ctx.options.shell.as_str();
    let quoted = format!("\"{script}\"");
    if !arg_text.contains(&quoted) {
        return expand_variables(script, Some(&ctx.vars), shell);
    }
    let expanded = js::units(&expand_variables(&quoted, Some(&ctx.vars), shell));
    js::string(js::slice(&expanded, 1, expanded.len().saturating_sub(1)))
}

/// The hits of the script's body; `rest` the words after the shell word, `arg_text` the text after it. None for an inline
/// `-c` string, a shell that reads stdin, a committed script or no operands.
pub fn shell_script_hits(rest: &[Word], ctx: &ScanContext, arg_text: &str) -> Vec<Hit> {
    let blind: Vec<String> = rest.iter().map(|r| unquoted(&r.w).to_string()).collect();
    let invocation = shell_invocation(&path_operands(arg_text, blind, &ctx.options.shell));
    let named = rest.iter().map(|r| r.w.as_str()).collect::<Vec<_>>().join(" ");
    if invocation.inline || invocation.stdin {
        return Vec::new();
    }
    if invocation.broken {
        return refuse(ctx, "a shell whose arguments name no script file the scan can identify", &named);
    }
    let Some(operand) = invocation.script else { return Vec::new() };
    let script = script_path(&operand, arg_text, ctx);
    if script.contains(['$', '`']) {
        return refuse(ctx, "a shell script whose path a variable or a substitution supplies", &named);
    }
    if ctx.options.script_depth >= MAX_SCRIPT_DEPTH {
        return refuse(ctx, "shell scripts run more than three deep", &named);
    }
    if written_earlier(&script, ctx) {
        return refuse(ctx, "a shell script that another part of the same command may write, copy or move", &named);
    }
    let body = match read_script_file(&script, ctx) {
        Script::Body(body) => body,
        Script::Committed => return Vec::new(),
        Script::Unread => return refuse(ctx, "a shell script the scan cannot read", &named),
    };
    let mut options: ScanOptions = ctx.options.clone();
    options.shell = "bash".to_string();
    options.script_depth += 1;
    options.ancestors = ancestry(ctx);
    options.outer = None;
    options.code_fed = false;
    scan_all_shell_writes(&body, &options)
        .into_iter()
        .map(|found| with_from(found, |f| command_cwd(&body, &ctx.options.cwd, segment_of(f), "bash", ctx.options.env)))
        .collect()
}
