//! The Stop half of flush: warnings that only reach the transcript, then the once-only blocks in one message.

use std::collections::HashMap;

use hook_core::{Answer, Call};
use hook_reply_rules::landed_commits::TURN_SKEW_MS;
use hook_reply_rules::stop::{digest, field, or_empty, set, turn_store};
use hook_reply_rules::turn_transcript::{turn_start_of, Turn};
use hook_session_rules::orphan_verify::{look_later, settled};
use kit_base::jstext;
use kit_store::block_triage::triage_footer;
use kit_store::cache::{project_documents, project_items, say_once, Query, Unavailable};
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::questions::orphan_shells::{nag_text, orphan_shells, project_slug, OrphanQuery, ORPHAN_AGE_MIN};
use kit_store::questions::question_asks::asked_entries;
use kit_store::questions::uat_day::{note_activity, stop_check, uat_root, UAT_CHECK};
use kit_store::session::session_mtime_ms;

use crate::{landings, rulings, wiring, Store};

const ORPHAN_CHECK: &str = "orphan-shells";
/// The statuses of a question still to be answered.
const OPEN: &[&str] = &["open", "todo", "doing"];

/// The questions this session asked today that are still open.
fn open_asks(call: &Call, root: &str, session: &str) -> Result<String, Unavailable> {
    // Most stops find no open question, and then no text is read.
    let query = Query { stores: &["questions"], statuses: OPEN, ..Query::default() };
    if session.is_empty() || or_empty(&call.env, root, project_items(&call.env, root, query))?.is_empty() {
        return Ok(String::new());
    }
    let documents = or_empty(&call.env, root, project_documents(&call.env, root, &["questions"], &[]))?;
    let now = call.iso_now();
    let today = now.get(..10).unwrap_or("");
    let open: Vec<&str> = documents
        .iter()
        .filter(|d| d.file.strip_prefix("questions/").is_some_and(|name| !name.contains('/') && !name.starts_with('_')))
        .filter(|d| OPEN.contains(&d.status.as_str()))
        .filter(|d| asked_entries(&d.body).iter().any(|ask| ask.session == session && ask.date == today))
        .map(|d| d.id.as_str())
        .collect();
    if open.is_empty() {
        return Ok(String::new());
    }
    let lines: String = open.iter().map(|id| format!("    {id} — answered? write the Resolution: t resolve {id} \"<answer>\"\n")).collect();
    Ok(format!("⚠ This session asked {} question(s) that are still open:\n{lines}", open.len()))
}

/// Background shells this session started and never closed. One seen for the first time is looked into beside the stop and
/// named at the next.
fn orphans(call: &Call, root: &str, session: &str) -> String {
    if session.is_empty() {
        return String::new();
    }
    let project = project_slug(root);
    let commands = HashMap::new();
    let skip = |id: &str| path_excluded(root, ORPHAN_CHECK, &format!("{id}.output"));
    let query = OrphanQuery { project: &project, session: Some(session), ids: None, min_age_min: ORPHAN_AGE_MIN, commands: &commands, now_ms: call.clock.now_ms, skip: &skip };
    let (mut list, open) = settled(orphan_shells(&query, &call.env), call.clock.now_ms);
    list.extend(open.iter().filter(|row| row.unverified).cloned());
    look_later(open, &project, call.clock.now_ms, &call.env);
    if list.is_empty() {
        String::new()
    } else {
        nag_text(&list, &call.transcript())
    }
}

/// The anchor nudge: the turn landed work and `SESSION.md` was not written since it began.
fn anchor_nudge(call: &Call, root: &str, turn_start_ms: i64, touched_ms: f64, noted: &[String]) -> Result<String, Unavailable> {
    if turn_start_ms == 0 || touched_ms >= (turn_start_ms - TURN_SKEW_MS) as f64 {
        return Ok(String::new());
    }
    let Some(work) = landings::work_since(call, root, turn_start_ms, noted)? else { return Ok(String::new()) };
    Ok(format!(
        "⚠ SESSION.md is the resume anchor and wasn't updated this turn, but {work} landed.\nThe rule: flush at every commit, landing receipt and decision, the same turn, before replying. Run t session \"<state + next steps>\" (or --file <draft>): it adds a dated line and deletes nothing. Never --replace unless the draft is the complete anchor. Then stop.\n"
    ))
}

#[cfg(test)]
mod tests {
    use hook_core::testing::{TempDir, TestCall};
    use kit_base::exec::git_try;
    use kit_store::questions::uat_day::uat_log;
    use serde_json::json;

    use super::*;

    const NOW: i64 = 1_800_000_000_000;
    const OVER_A_DAY_MS: i64 = 90_000_000;

    #[test]
    fn a_stop_in_the_framework_submodule_is_answered_by_the_projects_handoffs() {
        let temp = TempDir::new("uat-submodule");
        let (game, framework) = (temp.path("game"), temp.path("game/fw"));
        temp.write("game/.ai/config.yml", "");
        temp.write("game/fw/.ai/config.yml", "");
        let call = TestCall::new(json!({ "hook_event_name": "Stop", "session_id": "S1", "last_assistant_message": "done" }))
            .cwd(&framework)
            .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
            .env("CLAUDE_PROJECT_DIR", "")
            .now_ms(NOW)
            .build();
        for (dir, args) in [
            (&temp.path(""), &["init", "-q", "game"][..]),
            (&game, &["init", "-q", "fw"]),
            (&framework, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x"]),
            (&game, &["add", "fw"]),
        ] {
            assert!(git_try(args, dir, &call.env).ok, "{args:?}");
        }
        // More than a day of work counted in each store, and no handoff in either.
        for root in [uat_root(&framework, &call.env), framework.clone()] {
            let state = json!({ "handoffAt": "", "workMs": OVER_A_DAY_MS, "firstMs": 0, "lastBeatMs": NOW });
            turn_store(&call).write(&root, &state, "uat-day");
        }
        let turn = Turn::default();
        assert!(uat(&call, &framework, &turn).contains("UAT HANDOFF OVERDUE"));
        std::fs::write(uat_log(&uat_root(&framework, &call.env)), "{\"at\":\"2026-01-01T00:00:00.000Z\",\"run\":\"x\",\"do\":\"y\"}\n").expect("a record");
        assert_eq!(uat(&call, &framework, &turn), "");
    }
}

/// Counted and checked for the project the session works in, whose handoffs a submodule's own store does not hold.
fn uat(call: &Call, store_root: &str, turn: &Turn) -> String {
    let root = &uat_root(store_root, &call.env);
    if path_excluded(root, UAT_CHECK, root) {
        return String::new();
    }
    let turns = turn_store(call);
    note_activity(&turns, root, call.clock.now_ms);
    let carried = field(call, "last_assistant_message");
    let reply = match jstext::trim(carried).is_empty() {
        true => turn.last_assistant.as_deref().unwrap_or(""),
        false => carried,
    };
    // The footer reads the whole transcript, so only a block asks for it.
    stop_check(&turns, root, reply, set(call, "stop_hook_active"), call.clock.now_ms, &|| exclude_footer(UAT_CHECK, &call.transcript()))
}

pub fn answer(call: &Call, store: &Store, mut notes: String) -> Answer {
    let root = store.root.as_str();
    let session = field(call, "session_id");
    let mut unchecked: Option<Unavailable> = None;
    // The catch-all store's commits are other sessions' syncs, so it has no anchor to nudge and no work of its own.
    if !store.unbounded {
        match call.env.timed("flush.asks", || open_asks(call, root, session)) {
            Ok(text) => notes.push_str(&text),
            Err(why) => unchecked = Some(why),
        }
        notes.push_str(&call.env.timed("flush.orphans", || orphans(call, root, session)));
    }
    let turn = call.env.timed("flush.turn", || digest(call).map(|digest| turn_start_of(&digest)).unwrap_or_default());
    let stop_active = set(call, "stop_hook_active");
    let rulings = call.env.timed("flush.rulings", || rulings::at_stop(call, root, turn.turn_start_ms, stop_active)).unwrap_or_else(|why| {
        unchecked = Some(why);
        rulings::RulingStop::default()
    });
    if !rulings.warn.is_empty() {
        notes.push_str(&format!("{}\n", rulings.warn));
    }
    // Read before the landing lines move it.
    let touched_ms = session_mtime_ms(root);
    let noted = call.env.timed("flush.landings", || {
        match !store.unbounded && turn.turn_start_ms != 0 && landings::may_have_landed(call, root, turn.turn_start_ms) {
            true => landings::note_landings(call, root, turn.turn_start_ms),
            false => Vec::new(),
        }
    });
    let anchor = match store.unbounded || stop_active {
        true => String::new(),
        false => call.env.timed("flush.anchor", || anchor_nudge(call, root, turn.turn_start_ms, touched_ms, &noted)).unwrap_or_else(|why| {
            unchecked = Some(why);
            String::new()
        }),
    };
    let uat = if store.unbounded { String::new() } else { call.env.timed("flush.uat", || uat(call, root, &turn)) };
    let mut blocks: Vec<String> = [rulings.block, anchor, uat].into_iter().filter(|block| !block.is_empty()).collect();
    let wiring = call.env.timed("flush.wiring", || wiring::warning(call));
    if let Some(said) = unchecked.and_then(|why| say_once(&call.env, session, &why)) {
        notes.push_str(&said);
    }
    if blocks.is_empty() {
        return match wiring.is_empty() {
            true => Answer::pass().note(&notes),
            false => Answer::refuse(format!("{wiring}\n")).note(&notes),
        };
    }
    blocks.extend(Some(wiring).filter(|line| !line.is_empty()));
    Answer::refuse(format!("{}{}", blocks.join("\n"), triage_footer(&call.transcript()))).note(&notes)
}
