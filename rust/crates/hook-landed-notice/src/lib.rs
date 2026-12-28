//! UserPromptSubmit, and PostToolUse on a delegation or a message (hooks/landed-notice.mjs): the commits the reply has to
//! name are put in the coordinator's context, each once a session. A task notification continues the turn; a typed prompt
//! starts one, so only unpushed commits count then.

pub mod pending;

use std::cell::OnceCell;

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use hook_framework_drift_stop::{may_have_unowned, unowned_notice};
use hook_reply_rules::announced_landings::unannounced;
use hook_reply_rules::landed_commits::Commit;
use hook_reply_rules::stop::{digest, field, session};
use hook_reply_rules::turn_transcript::{is_system_notice, turn_start_of};
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use serde_json::{json, Value};
use tree_changes::turns_of;

pub const CHECK: &dyn Check = &LandedNotice;

const MAX_REMEMBERED: usize = 200;
const AGENT_WRITES_BUDGET: Budget = Budget { ms: 2_000, starts: 30 };
/// The slot of git's answers per repo ([`pending::pending`]).
const GIT_ANSWERS: &str = "landed-git";

pub struct LandedNotice;

/// Reads what the notice reads from the session's transcripts, into the caches of this process. Writes nothing.
pub fn read_ahead(transcript: &str) {
    if is_local(transcript, Style::native()) {
        let _ = kit_store::transcript::read(transcript);
        hook_framework_drift_stop::read_ahead(transcript);
    }
}

/// Has git's answer about `root` ready before the prompt that needs it ([`pending::warm`]).
pub fn warm(root: &str, env: &kit_base::Env) {
    pending::warm(root, env);
}

impl Check for LandedNotice {
    fn name(&self) -> &'static str {
        "landed-notice"
    }

    fn check_id(&self) -> &'static str {
        "landed-since-reply"
    }

    // A session whose agents wrote files pays for git in the framework checkouts at each prompt.
    fn budget_for(&self, call: &Call) -> Budget {
        if call.event() == Event::UserPromptSubmit && may_have_unowned(call) { AGENT_WRITES_BUDGET } else { Budget::ORDINARY }
    }

    // A prompt on which no ref moved reads files and starts nothing.
    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let prompted = call.event() == Event::UserPromptSubmit;
        let unowned = prompted.then(|| call.env.timed("landed.unowned", || unowned_notice(call))).flatten();
        let landed = call.env.timed("landed.commits", || self.landed(call, prompted));
        let text: Vec<String> = [landed, unowned].into_iter().flatten().collect();
        if text.is_empty() {
            return Ok(Answer::pass());
        }
        let text = text.join("\n\n");
        Ok(if prompted { Answer::pass().print(&format!("{text}\n")) } else { Answer::pass().context(text) })
    }
}

impl LandedNotice {
    /// The landed commits the reply has not named yet, each listed once a session.
    fn landed(&self, call: &Call, prompted: bool) -> Option<String> {
        let root = call.root();
        // Read only for a turn that continues, or once there is a commit to judge.
        let transcript = OnceCell::new();
        let read = || transcript.get_or_init(|| digest(call)).clone();
        let continues = !prompted || is_system_notice(field(call, "prompt"));
        let turn_start_ms = continues.then(read).flatten().map_or(0, |d| turn_start_of(&d).turn_start_ms);
        let named = |shas: Vec<String>| {
            let Some(transcript) = read() else { return shas };
            let commits = shas.into_iter().map(|sha| Commit { sha, ..Commit::default() });
            unannounced(commits.collect(), transcript.shas_named_before()).into_iter().map(|c| c.sha).collect()
        };
        let turns = turns_of(call);
        let mut memo = turns.read(&root, GIT_ANSWERS).unwrap_or_else(|| json!({}));
        let held = memo.clone();
        let found = pending::pending(&root, turn_start_ms, &call.env, &mut memo, &named);
        if memo != held {
            turns.write(&root, &memo, GIT_ANSWERS);
        }
        if found.is_empty() || call.time_is_up() {
            return None;
        }
        let safe: String = session(call).chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let slot = format!("landed-notice-{safe}");
        let state = turns.read(&root, &slot).unwrap_or_default();
        let listed: Vec<&str> = state["listed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let text = pending::notice(&found, &listed)?;
        let mut all: Vec<&str> = listed.clone();
        for commit in &found {
            if !all.contains(&commit.sha.as_str()) {
                all.push(&commit.sha);
            }
        }
        let kept = &all[all.len().saturating_sub(MAX_REMEMBERED)..];
        turns.write(&root, &json!({ "listed": kept }), &slot);
        Some(text)
    }
}
