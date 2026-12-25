//! UserPromptSubmit, and PostToolUse on a delegation or a message (hooks/landed-notice.mjs): the commits the reply has to
//! name are put in the coordinator's context, each once a session. A task notification continues the turn; a typed prompt
//! starts one, so only unpushed commits count then.

pub mod pending;

use std::cell::OnceCell;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_reply_rules::announced_landings::unannounced;
use hook_reply_rules::landed_commits::Commit;
use hook_reply_rules::stop::{digest, field, session};
use hook_reply_rules::turn_transcript::{is_system_notice, turn_start_of};
use serde_json::{json, Value};
use tree_changes::turns_of;

pub const CHECK: &dyn Check = &LandedNotice;

const MAX_REMEMBERED: usize = 200;
/// The slot of git's answers per repo ([`pending::pending`]).
const GIT_ANSWERS: &str = "landed-git";

pub struct LandedNotice;

impl Check for LandedNotice {
    fn name(&self) -> &'static str {
        "landed-notice"
    }

    fn check_id(&self) -> &'static str {
        "landed-since-reply"
    }

    // A prompt on which no ref moved reads files and starts nothing.
    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let prompted = call.event() == Event::UserPromptSubmit;
        // Read only for a turn that continues, or once there is a commit to judge.
        let transcript = OnceCell::new();
        let read = || transcript.get_or_init(|| digest(call)).clone();
        let continues = !prompted || is_system_notice(field(call, "prompt"));
        let turn_start_ms = continues.then(read).flatten().map_or(0, |d| turn_start_of(&d).turn_start_ms);
        let named = |shas: Vec<String>| {
            let Some(transcript) = read() else { return shas };
            let commits = shas.into_iter().map(|sha| Commit {
                short_sha: sha.clone(),
                sha,
                subject: String::new(),
                ids: Vec::new(),
                author_email: String::new(),
                committed_ms: 0,
            });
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
            return Ok(Answer::pass());
        }
        let safe: String = session(call).chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let slot = format!("landed-notice-{safe}");
        let state = turns.read(&root, &slot).unwrap_or_default();
        let listed: Vec<&str> = state["listed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let Some(text) = pending::notice(&found, &listed) else {
            return Ok(Answer::pass());
        };
        let mut all: Vec<&str> = listed.clone();
        for commit in &found {
            if !all.contains(&commit.sha.as_str()) {
                all.push(&commit.sha);
            }
        }
        let kept = &all[all.len().saturating_sub(MAX_REMEMBERED)..];
        turns.write(&root, &json!({ "listed": kept }), &slot);
        Ok(if prompted { Answer::pass().print(&format!("{text}\n")) } else { Answer::pass().context(text) })
    }
}
