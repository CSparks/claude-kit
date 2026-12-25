//! UserPromptSubmit and PostToolUse: records the questions the maintainer writes, word for word (hooks/asked-capture.mjs).
//! A message typed while a turn runs reaches no prompt hook, so each tool call reads the transcript's new bytes. A prompt
//! also carries the answers given since the last one to what the same session asked.

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_reply_rules::asked_notice::{address_notice, answers_notice, recorded_notice, AskedRecord};
use hook_reply_rules::asked_page::{questions_url, write_page};
use hook_reply_rules::asked_scan::{capture_messages, human_messages, scan_or_skip, scan_transcript, Captured, NewQuestion, Scan};
use hook_reply_rules::asked_store::{add_question, asked_dir, mark_told, unannounced, Record};
use hook_reply_rules::project_name::{cached_registry, project_name_for};
use hook_reply_rules::stop::{field, session};
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use serde_json::json;

use crate::web_ui::{address_told, live_lease, mark_address_told, web_dir};

const CHECK_ID: &str = "asked-capture";

pub struct AskedCapture;

impl Check for AskedCapture {
    fn name(&self) -> &'static str {
        "asked-capture"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        if !call.agent().is_empty() || (!root.is_empty() && call.adopted() && call.excluded(CHECK_ID, ".")) {
            return Ok(Answer::pass());
        }
        let (dir, session, now_ms) = (asked_dir(&call.env), session(call), call.clock.now_ms);
        let project = project_name_for(if root.is_empty() { &call.cwd } else { &root }, &cached_registry(&call.env));
        let transcript = Some(field(call, "transcript_path")).filter(|path| !path.is_empty() && is_local(path, Style::native()));
        let mut made: Vec<Record> = Vec::new();
        let mut take = |captured: Captured<Record>| {
            made.extend(captured.made);
            captured.error.map_or(Ok(()), Err)
        };
        let mut add = |question: &NewQuestion| add_question(&dir, question, now_ms);
        let prompted = call.event() == Event::UserPromptSubmit;
        if prompted {
            let typed = json!({ "type": "user", "message": { "content": field(call, "prompt") }, "timestamp": call.iso_now() });
            take(capture_messages(&project, session, &human_messages(&[typed]), "prompt", &mut add))?;
        }
        if let Some(file) = transcript {
            let scan = Scan { dir: &dir, file, session, project: &project };
            take(if prompted { scan_or_skip(&scan, now_ms, &mut add) } else { scan_transcript(&scan, now_ms, &mut add) })?;
        }
        let unseen = if prompted { unannounced(&dir, session, &project, now_ms) } else { Vec::new() };
        let web = web_dir(&call.env);
        let tell_address = prompted && !address_told(&web) && live_lease(&web).is_some();
        if made.is_empty() && unseen.is_empty() && !tell_address {
            return Ok(Answer::pass());
        }
        write_page(&dir, &call.env)?;
        let mut parts = Vec::new();
        if tell_address {
            mark_address_told(&web, &call.iso_now())?;
            parts.push(address_notice(&questions_url(&dir, &call.env)));
        }
        if !unseen.is_empty() {
            let ids: Vec<&str> = unseen.iter().map(|r| r.id.as_str()).collect();
            mark_told(&dir, &ids, session, &call.iso_now())?;
            parts.push(answers_notice(&notices(&unseen), &questions_url(&dir, &call.env)));
        }
        if !made.is_empty() {
            parts.push(recorded_notice(&notices(&made)));
        }
        Ok(Answer::pass().context(parts.join("\n\n")))
    }
}

fn notices(records: &[Record]) -> Vec<AskedRecord<'_>> {
    records.iter().map(Record::notice).collect()
}
