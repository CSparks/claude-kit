//! A shell command or script that writes a source file by hand (hooks/lib/shell-source-write.mjs): redirect, tee,
//! mv/rm/cp, sed/perl -i, a PowerShell cmdlet, `node -e`, a heredoc or scratch script. Each hit is a JSON object with
//! the JavaScript's keys (`path`, `ambiguous`, `ambiguity`, `outsideTo`, `deletes`, `from`, `copyVariable`,
//! `unresolved`, `sweep`, `discard`, `always`, `mtimeOnly`, `segment`).

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;
use serde_json::{json, Value};

use crate::hits::scan_types::{Ambiguous, Hit, Removals, ScanOptions, ScanPolicy, Sweep};
use crate::hits::shell_write_scan::patterns::fs_write;
use crate::hits::shell_write_scan::scan_all_shell_writes;
use crate::hits::shell_write_target::write_call_targets;
use crate::inert::kit_led::KitCall;
use crate::js;
use crate::source_path::slashed;

use super::fed_code_writes::fed_write_trigger;
use super::given_code_writes::given_write_trigger;
use super::{around, pattern};

pub use crate::source_path::{is_generated_path, is_source_path};

pub const AMBIGUOUS_PATH: &str = "(ambiguous quoting)";
const SPAN_LENGTH: usize = 80;

static QUOTED_SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"(?i)['"`]([^'"`{s}]+\.(?:{ext}))['"`]"#,
        s = js::SPACE_CLASS,
        ext = crate::source_path::SOURCE_EXT
    ))
});
static MODULE_SPECIFIER: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    around(&format!(
        r#"(?<![A-Za-z0-9_])(?:from|import|require)[{s}]*\(?[{s}]*(['"`])[^'"`\n]*\1"#,
        s = js::SPACE_CLASS
    ))
});

struct SourcePolicy<'a> {
    env: &'a Env,
}

impl SourcePolicy<'_> {
    fn is_source(&self, path: &str) -> bool {
        is_source_path(path, self.env)
    }
}

fn ambiguity_hit(reason: &str, at: usize, span: &str, trigger: &str, code: bool) -> Hit {
    let mut ambiguity = serde_json::Map::new();
    ambiguity.insert("reason".into(), reason.into());
    if code {
        ambiguity.insert("code".into(), true.into());
    }
    ambiguity.insert("at".into(), at.into());
    ambiguity.insert("span".into(), span.into());
    ambiguity.insert("trigger".into(), trigger.into());
    json!({ "path": AMBIGUOUS_PATH, "ambiguous": true, "ambiguity": Value::Object(ambiguity) })
}

impl ScanPolicy for SourcePolicy<'_> {
    fn hit(&self, path: &str) -> Option<Hit> {
        self.is_source(path).then(|| json!({ "path": slashed(path) }))
    }

    fn code_hit(&self, code: &str) -> Vec<Hit> {
        if fs_write(code).is_none() {
            return Vec::new();
        }
        if let Some(targets) = write_call_targets(code) {
            return targets.iter().find_map(|path| self.hit(path)).into_iter().collect();
        }
        let mut rest = String::new();
        let mut kept = 0;
        for found in MODULE_SPECIFIER.find_iter(code).map_while(Result::ok) {
            rest.push_str(&code[kept..found.start()]);
            rest.push(' ');
            kept = found.end();
        }
        rest.push_str(&code[kept..]);
        let first = QUOTED_SOURCE.captures_iter(&rest).find_map(|c| c.get(1).and_then(|path| self.hit(path.as_str())));
        first.into_iter().collect()
    }

    fn judges_ambiguity(&self) -> bool {
        true
    }

    fn ambiguous(&self, unread: &Ambiguous) -> Option<Hit> {
        Some(ambiguity_hit(&unread.reason, unread.at, &unread.span, &unread.trigger, false))
    }
}

/// A removal the scan cannot tie to one file.
struct SourceRemovals;

impl Removals for SourceRemovals {
    fn unresolved(&self, operand: &str) -> Hit {
        json!({ "path": operand, "unresolved": operand })
    }

    fn sweep(&self, sweep: &Sweep) -> Hit {
        json!({
            "path": sweep.path, "sweep": sweep.what, "discard": sweep.verb, "deletes": true, "always": sweep.always,
        })
    }
}

/// Every hit of the command, which starts in `call.cwd`. A hit tagged `outsideTo` is a source operand of a proven cp or
/// mv: the gate drops it when that destination lands outside every adopted repo.
pub fn shell_source_writes(command: &str, call: &KitCall, shell: &str) -> Vec<Hit> {
    let policy = SourcePolicy { env: call.env };
    let mut options = ScanOptions::new(&policy, call, shell);
    options.exempt_by_destination = true;
    options.removals = Some(&SourceRemovals);
    let hits = scan_all_shell_writes(command, &options);
    if !hits.is_empty() {
        return hits;
    }
    let is_source = |path: &str| policy.is_source(path);
    let mut reason = fed_write_trigger(command, shell, &is_source).to_string();
    if reason.is_empty() {
        reason = given_write_trigger(command, shell, &is_source);
    }
    if reason.is_empty() {
        return hits;
    }
    let units = js::units(command);
    let span = js::string(js::slice(&units, 0, SPAN_LENGTH));
    vec![ambiguity_hit(&reason, 0, &span, "the code the interpreter is handed", true)]
}

/// The first hit no destination can lift.
pub fn shell_source_write(command: &str, call: &KitCall, shell: &str) -> Option<Hit> {
    let lifted = |hit: &Hit| hit.get("outsideTo").and_then(Value::as_str).is_some_and(|to| !to.is_empty());
    shell_source_writes(command, call, shell).into_iter().find(|hit| !lifted(hit))
}
