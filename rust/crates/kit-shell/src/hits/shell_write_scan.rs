//! Finds the hand write in a shell command (redirect, mv/rm/cp, `sed -i`, a PowerShell cmdlet, `node -e`, a heredoc, a
//! scratch script, a patch apply) aimed at a path some gate protects. The caller supplies the policy.
//!
//! A write tool counts wherever its name appears as a word: no wrapper is parsed, so a deny gate cannot be steered by how
//! a wrapper takes its options. The one text blanked is the quoted remote command of an ssh call. A segment led by a
//! reader or a kit verb is no write tool, but its redirects are judged. An `install` that a known non-copying command owns
//! is that tool's work.

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::{json, Value};

use super::in_place_edit::awk_in_place_text;
use super::inert_argument_functions::inert_argument_functions;
use super::package_install::blank_segment_installs;
use super::printed_strings::mask_printed_strings;
use super::scan_types::{tagged, Ambiguous, Hit, ScanContext, ScanOptions};
use crate::inert::kit_led::{kit_led, KitCall};
use crate::inert::prose_segments::runs_text;
use crate::inert::shell_variables::assigned_values;
use crate::shell_cwd::command_cwd;
use crate::shell_segments::{blind_segments, segments, Segment};
use crate::targets::code_fed_hits::{code_fed_hits, feeds_code};
use crate::targets::git_discards::discards_blind;
use crate::targets::outer_values::with_outer;
use crate::targets::patch_apply::applies_patch;
use crate::targets::redirect_targets::redirect_targets;
use crate::targets::touch_place::touch_place_known;
use crate::targets::variable_leader::leader_values;
use crate::targets::written_script_hits::written_script_hits;

pub mod patterns;
mod segment;
mod tool;

pub use segment::judge_segment;

/// Every hit of the command, each tagged with the index of its segment.
pub fn scan_all_shell_writes(command: &str, options: &ScanOptions) -> Vec<Hit> {
    let shell = options.shell.as_str();
    let line = mask_printed_strings(command, shell);
    let parts = segments(&line, shell);
    let text = parts.text.as_str();
    if let Some(ambiguity) = parts.ambiguity.as_ref().filter(|_| options.policy.judges_ambiguity()) {
        let dir = command_cwd(command, &options.cwd, None, shell, options.env);
        let trigger = blind_write(options, text, &dir, None);
        if trigger.is_empty() {
            return Vec::new();
        }
        let unread = Ambiguous {
            reason: ambiguity.reason.to_string(),
            at: ambiguity.at,
            span: ambiguity.span.clone(),
            trigger,
        };
        return vec![options.policy.ambiguous(&unread).unwrap_or_default()];
    }
    let mut hits = if options.code_fed { Vec::new() } else { written_script_hits(command, &parts, options) };
    if !options.code_fed && feeds_code(text, shell, command) {
        hits.extend(code_fed_hits(text, options));
        return hits;
    }
    let outer = options.outer.as_ref();
    let variables = with_outer(assigned_values(&parts, shell), outer.map(|o| &o.vars), text, shell);
    let leaders = with_outer(leader_values(&parts, shell), outer.map(|o| &o.leaders), text, shell);
    for (at, part) in parts.parts.iter().enumerate() {
        let earlier: Vec<&str> = parts.parts[..at].iter().map(|s| s.text.as_str()).collect();
        let mut scoped = options.clone();
        scoped.cwd = command_cwd(command, &options.cwd, Some(at), shell, options.env);
        let ctx = ScanContext {
            options: scoped,
            start_dir: options.cwd.clone(),
            parts: &parts,
            raw: command,
            at,
            vars: variables.get(at).cloned().unwrap_or_default(),
            leaders: leaders.get(at).cloned().unwrap_or_default(),
            functions: inert_argument_functions(&earlier.join(" ; ")),
            touch_place_known: touch_place_known(&parts.parts, at, command, &options.cwd, options.env),
            depth: 0,
        };
        hits.extend(judge_segment(&part.text, &ctx).into_iter().map(|found| tagged(found, [("segment", json!(at))])));
    }
    hits
}

/// The first hit.
pub fn scan_shell_writes(command: &str, options: &ScanOptions) -> Option<Hit> {
    scan_all_shell_writes(command, options).into_iter().next().filter(|hit| !matches!(hit, Value::Null))
}

/// What judging a kit call in `dir` reads.
fn kit_call<'a>(options: &ScanOptions<'a>, dir: &'a str) -> KitCall<'a> {
    KitCall { cwd: dir, kit_root: options.kit_root, env: options.env, turns: options.turns }
}

/// The write-word search that ignores quoting, for text no segment of which can be trusted: the write word, `>` target or
/// write call that makes it a hit, empty for none. `pieces` are the exact segments when the line's quoting resolved; `dir`
/// is the directory a kit verb is read from. A piece a kit verb leads is a read-only search, its redirects still judged.
pub fn blind_write(options: &ScanOptions, text: &str, dir: &str, pieces: Option<&[Segment]>) -> String {
    let blind;
    let pieces = match pieces {
        Some(pieces) => pieces,
        None => {
            blind = blind_segments(text);
            &blind
        }
    };
    let call = kit_call(options, dir);
    let (kit, rest): (Vec<&Segment>, Vec<&Segment>) =
        pieces.iter().partition(|s| kit_led(&s.text, &call) && !runs_text(&s.text));
    let redirect = kit
        .iter()
        .flat_map(|s| redirect_targets(&s.text, false, ""))
        .find(|target| options.policy.hit(target).is_some());
    if let Some(target) = redirect {
        return format!("> {target}");
    }
    let joined: Vec<String> = rest.iter().map(|s| blank_segment_installs(&s.text, &options.shell)).collect();
    let joined = patterns::HARMLESS_REDIRECT.replace_all(&joined.join(" ; "), " ").into_owned();
    let rest = patterns::without_remove_container_flag(&joined);
    if let Some(token) = patterns::write_token(&rest) {
        return token.to_string();
    }
    if awk_in_place_text(&rest) {
        return "awk inplace".to_string();
    }
    if applies_patch(&rest) {
        return "a patch apply".to_string();
    }
    if options.removals.is_some() && discards_blind(&rest, options.env) {
        return "a git discard".to_string();
    }
    patterns::fs_write(&rest).unwrap_or_default().to_string()
}

/// True when the real path `path` lies in the real path of the temp folder.
pub(crate) fn under_temp(path: &str, env: &Env) -> bool {
    let style = Style::native();
    let folded = |p: &str| if env.is_windows() { p.to_lowercase() } else { p.to_string() };
    let Some(temp) = jspath::realpath(&jspath::resolve(style, &env.temp_dir(), &[])) else { return false };
    let temp = folded(temp.trim_end_matches(style.sep()));
    folded(path)
        .strip_prefix(&temp)
        .is_some_and(|rest| rest.is_empty() || rest.strip_prefix(style.sep()).is_some_and(|r| !r.starts_with("..")))
}

/// The text of a script under the temp folder; empty elsewhere or when unreadable. Scratch scripts are judged, repo
/// scripts are not.
pub fn read_temp_script(path: &str, cwd: &str, env: &Env) -> String {
    let absolute = jspath::resolve(Style::native(), cwd, &[path]);
    match jspath::realpath(&absolute) {
        Some(real) if under_temp(&real, env) => {
            std::fs::read(&real).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
        }
        _ => String::new(),
    }
}
