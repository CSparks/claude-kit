//! Shows what the project's framework offers where the work is taken up (KIT-T2688): an agent gets the whole map with its
//! first tool result, since the text of its start is full; a message or a brief about one kind of work brings that row
//! again, once per session and row. Advisory: it refuses nothing.

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_reply_rules::stop::{field, session};
use hook_session_rules::framework_map::{rows_about, start_lines, ROWS_A_MESSAGE};
use kit_base::paths::{adopted, git_root};
use kit_store::exclusions::path_excluded;
use kit_store::frameworks::block_once::first_sighting;
use serde_json::Value;

use crate::session_words::of_prompt;

const CHECK_ID: &str = "framework-map";
/// How much of a brief says what it is about; further on it names every system it touches.
const BRIEF_CHARS: usize = 600;

pub struct FrameworkMapNotice;

fn is_new(call: &Call, what: &str) -> bool {
    first_sighting(&format!("{CHECK_ID}-{}-{what}", session(call)), "shown", &call.env)
}

/// The description of a dispatch and the opening of its prompt, tags apart.
fn brief(call: &Call) -> String {
    let of = |key: &str| call.payload.tool_input().get(key).and_then(Value::as_str).unwrap_or("");
    let tag = |line: &&str| !(line.trim_start().starts_with('[') && line.trim_end().ends_with(']'));
    let prompt = of("prompt").lines().filter(tag).collect::<Vec<_>>().join("\n");
    format!("{}\n{}", of("description"), prompt.chars().take(BRIEF_CHARS).collect::<String>())
}

fn rows_again(call: &Call, root: &str, text: &str) -> Option<String> {
    let new = rows_about(root, &call.kit_root, text).into_iter().filter(|found| is_new(call, &format!("{}-{}", found.framework, found.row.work)));
    let lines: Vec<String> = new.take(ROWS_A_MESSAGE).map(|found| format!("{} ({})", found.row.line(), found.framework)).collect();
    (!lines.is_empty()).then(|| format!("THE FRAMEWORK HAS THIS. Use and improve it there; do not build it again in the project:\n{}", lines.join("\n")))
}

impl Check for FrameworkMapNotice {
    fn name(&self) -> &'static str {
        "framework-map-notice"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let agent = call.agent();
        let first_result = call.event() == Event::PostToolUse;
        if first_result && (agent.is_empty() || !is_new(call, &agent)) {
            return Ok(Answer::pass());
        }
        // The session's project: a call may act in another one.
        let root = git_root(&call.cwd, &call.env);
        if !adopted(&root) || path_excluded(&root, CHECK_ID, ".") {
            return Ok(Answer::pass());
        }
        let said = match call.event() {
            Event::PostToolUse => Some(start_lines(&root, &call.kit_root).join("\n")).filter(|lines| !lines.is_empty()),
            Event::UserPromptSubmit => of_prompt(field(call, "prompt")).and_then(|message| rows_again(call, &root, &message.text)),
            _ => rows_again(call, &root, &brief(call)),
        };
        Ok(said.into_iter().fold(Answer::pass(), Answer::context))
    }
}
