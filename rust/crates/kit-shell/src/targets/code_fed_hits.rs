//! The hits of a command that may feed text into an interpreter. Closed by default: the policy's code judge reads the
//! whole text in the directory of each segment an interpreter word stands in, or of every segment when those are not read
//! exactly. The line is scanned as any command, except the node and python heredoc bodies that are proven inert: those
//! are cut, and each substitution an unquoted one runs is scanned as a command of its own. Every hit carries `from`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::json;

use super::file_name_words::mask_file_names;
use super::outer_values::with_outer;
use super::pattern;
use super::printer_substitutions::heredoc_substitutions;
use super::variable_leader::leader_values;
use crate::hits::scan_types::{segment_of, with_from, Ambiguous, Hit, Outer, ScanOptions, ScanPolicy};
use crate::hits::shell_write_scan::{blind_write, scan_all_shell_writes};
use crate::inert::heredoc_split::{interpreter_mentions, names_interpreter, split_heredocs, HeredocSplit};
use crate::inert::inert_code_body::proven_inert;
use crate::inert::inert_spans::{blank_spans, inert_spans, pipes_only_into_readers};
use crate::inert::shell_capable_code::is_shell_capable;
use crate::inert::shell_variables::assigned_values;
use crate::js;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::segments;

pub const UNREAD_PATH: &str = "(unread code)";
const SPAN_LENGTH: usize = 80;

static FEEDS_STDIN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[<|]"));

/// The first units of a text, as a block message shows them.
pub(super) fn span_of(text: &str) -> String {
    js::string(js::slice(&js::units(text), 0, SPAN_LENGTH))
}

/// The blocking hit for text the scan cannot read: the gate's own when it builds one, else a generic one.
pub fn unread_hit(policy: &dyn ScanPolicy, unread: &Ambiguous) -> Hit {
    policy.ambiguous(unread).unwrap_or_else(|| {
        let ambiguity = json!({ "reason": unread.reason, "at": unread.at, "span": unread.span, "trigger": unread.trigger });
        json!({ "path": UNREAD_PATH, "ambiguous": true, "ambiguity": ambiguity })
    })
}

/// A pipe or input redirect stands in the text and an interpreter is named, or a feed is not placed exactly; `raw` is the
/// line before the data-heredoc cut. Text that feeds nothing is left out of the first two tests.
pub fn feeds_code(text: &str, shell: &str, raw: &str) -> bool {
    let open = blank_spans(text, &inert_spans(text, shell));
    if !FEEDS_STDIN.is_match(&open) {
        return false;
    }
    if !interpreter_mentions(&open).is_empty() {
        return true;
    }
    match split_heredocs(raw, shell) {
        None => names_interpreter(raw, shell),
        Some(split) => !split.code_ats.is_empty() || split.piped_code || !split.exact,
    }
}

pub fn code_fed_hits(text: &str, options: &ScanOptions) -> Vec<Hit> {
    let shell = options.shell.as_str();
    let base = options.cwd.as_str();
    let env = options.env;
    let split = split_heredocs(text, shell)
        .unwrap_or_else(|| HeredocSplit { bare: text.to_string(), piped_code: true, ..HeredocSplit::default() });
    let parts = segments(text, shell);
    let dir_at = |at: usize| command_cwd(text, base, Some(at), shell, env);
    let placed: Vec<usize> = if split.exact && !split.code_ats.is_empty() {
        split.code_ats.clone()
    } else {
        (0..parts.parts.len()).collect()
    };
    let mut code_dirs: Vec<String> = Vec::new();
    for dir in placed.into_iter().map(dir_at) {
        if !code_dirs.contains(&dir) {
            code_dirs.push(dir);
        }
    }
    let mut hits = Vec::new();
    for found in options.policy.code_hit(text) {
        hits.extend(code_dirs.iter().map(|dir| with_from(found.clone(), |_| dir.clone())));
    }
    let mut around = options.clone();
    around.code_fed = true;
    let scanned = scan_all_shell_writes(&split.bare, &around);
    let from_in = |command: &str, start: &str, found: &Hit| command_cwd(command, start, segment_of(found), shell, env);
    hits.extend(scanned.into_iter().map(|found| with_from(found, |f| from_in(&split.bare, base, f))));
    let outer = options.outer.as_ref();
    let variables = with_outer(assigned_values(&parts, shell), outer.map(|o| &o.vars), text, shell);
    let leaders = with_outer(leader_values(&parts, shell), outer.map(|o| &o.leaders), text, shell);
    for body in &split.expanded {
        let opened = dir_at(body.at);
        let mut nested = options.clone();
        nested.cwd.clone_from(&opened);
        nested.code_fed = false;
        nested.outer = Some(Outer {
            vars: variables.get(body.at).cloned().unwrap_or_default(),
            leaders: leaders.get(body.at).cloned().unwrap_or_default(),
        });
        for run in heredoc_substitutions(&body.text) {
            let found = scan_all_shell_writes(&run, &nested);
            hits.extend(found.into_iter().map(|found| with_from(found, |f| from_in(&run, &opened, f))));
        }
    }
    let readers_only = pipes_only_into_readers(text, shell);
    let searched = if readers_only { mask_file_names(text) } else { text.into() };
    let masked_parts = (readers_only && !parts.ambiguous()).then(|| segments(&searched, shell));
    let pieces = (!parts.ambiguous()).then(|| masked_parts.as_ref().map_or(&parts.parts, |m| &m.parts).as_slice());
    let trigger = if split.piped_code && (!proven_inert(text, "") || is_shell_capable(text)) {
        blind_write(options, &searched, base, pieces)
    } else {
        String::new()
    };
    if !trigger.is_empty() {
        let unread = Ambiguous {
            reason: "code piped into an interpreter that may reach a shell".to_string(),
            at: 0,
            span: span_of(text),
            trigger,
        };
        hits.push(unread_hit(options.policy, &unread));
    }
    hits
}
