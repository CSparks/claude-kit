//! Whether a shell segment runs a kit verb (`q`, `cap`, `t`, `node <kit script>`), whose quoted arguments and flag
//! values are data for the write scan, never a write target.

use std::sync::LazyLock;

use kit_base::Env;
use kit_store::turn_state::TurnStore;

use super::kit_runtime_script::is_kit_runtime_script;
use super::move_lines_call::{is_env_assignment, move_lines_call};
use super::node_args::node_script_path;
use super::own_q_call::own_q_call;
use crate::command_lead::{command_name, from_command_word};
use crate::js::SPACE_CLASS;
use crate::shell_segments::shell_args;

/// What judging a kit call reads besides the segment.
#[derive(Clone, Copy)]
pub struct KitCall<'a> {
    pub cwd: &'a str,
    /// The kit copy the running hooks come from.
    pub kit_root: &'a str,
    pub env: &'a Env,
    pub turns: &'a TurnStore,
}

/// The kit verbs, matched against ASCII-lowered text.
static KIT_TOOL: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^(?:t|cap|rem|q|asked|code-graph|gate-strictness)$")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
/// `r=$(t q x)`: the first word opens a substitution whose command is not the segment's command word.
static OPEN_SUBSTITUTION_ASSIGNMENT: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let source = r#"^[{S}]*[A-Za-z_][A-Za-z0-9_]*=(?:[^{S}"'`$]|\$(?!\())*(?:\$\([^{S})]*|`[^{S}`]*)(?=[{S}]|$)"#
        .replace("{S}", SPACE_CLASS);
    fancy_regex::Regex::new(&source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// The bare word typed is a kit verb: never a path, never a script name.
pub fn is_kit_tool(word: &str) -> bool {
    KIT_TOOL.is_match(&word.to_ascii_lowercase())
}

/// True for `q ...` or `node [flags] <kit script> ...`, never `node -e <code>`. `move-lines` counts only when its
/// arguments pass the move-lines guard.
pub fn kit_led(segment: &str, call: &KitCall) -> bool {
    // A match that gives up leaves the segment judged.
    if OPEN_SUBSTITUTION_ASSIGNMENT.is_match(segment).unwrap_or(true) {
        return false;
    }
    let text = from_command_word(segment);
    // An assignment in front of a kit verb can change which program starts, or what it loads.
    if shell_args(&segment[..segment.len() - text.len()]).iter().any(|w| is_env_assignment(w)) {
        return false;
    }
    if shell_args(text).first().is_some_and(|w| is_env_assignment(w)) {
        return false;
    }
    if let Some(moved) = move_lines_call(text, call) {
        return moved.problem.is_empty();
    }
    let args = shell_args(text);
    let Some(first) = args.first() else { return false };
    let leader = command_name(first);
    let script = if leader.eq_ignore_ascii_case("node") { node_script_path(&args[1..]) } else { String::new() };
    if !script.is_empty() {
        // A path held in a variable nothing resolved names no script, so the segment stays judged.
        return is_kit_runtime_script(&script, call.cwd, call.env) || own_q_call(text, &script, call);
    }
    !first.contains(['\\', '/']) && is_kit_tool(&leader)
}
