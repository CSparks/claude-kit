//! UserPromptSubmit and PostToolUse: puts the recorded rulings on a design before the session when the maintainer or
//! another session writes about it, so the answer rests on the record (KIT-T2497). A message sent while a turn runs reaches
//! no prompt hook; the next tool call finds it in the transcript. Advisory: it refuses nothing.

use std::fs;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_dispatch_rules::design_rulings::{design_rulings, ruling_line, Ruling};
use hook_reply_rules::stop::{field, session, turn_store};
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use kit_base::paths::{adopted, git_root};
use kit_store::exclusions::path_excluded;
use kit_store::frameworks::block_once::first_sighting;
use serde_json::json;

use crate::session_words::{between, of_prompt, Message};

const CHECK_ID: &str = "design-rulings";
/// How much of the transcript's end is read for the messages before a prompt, and how many of them count.
const EARLIER_BYTES: u64 = 2 * 1024 * 1024;
const EARLIER_MESSAGES: usize = 12;
/// The same rulings are listed again after this long: a compaction may have dropped them.
const LISTED_AGAIN_MS: i64 = 30 * 60 * 1000;

pub struct DesignRulingsNotice;

struct Transcript<'a> {
    file: &'a str,
    length: u64,
}

fn transcript(call: &Call) -> Option<Transcript<'_>> {
    let file = field(call, "transcript_path");
    let length = (!file.is_empty() && is_local(file, Style::native())).then(|| fs::metadata(file).ok()).flatten()?.len();
    Some(Transcript { file, length })
}

/// The messages that arrived since the last event of this session, while its turn ran. The first event only sets the mark.
fn arrived(call: &Call, transcript: &Transcript) -> Vec<Message> {
    let turns = turn_store(call);
    let read = turns.read(transcript.file, CHECK_ID).and_then(|mark| mark["offset"].as_u64());
    if read == Some(transcript.length) {
        return Vec::new();
    }
    let prompted = call.event() == Event::UserPromptSubmit;
    let from = read.filter(|&from| !prompted && from <= transcript.length);
    let (found, end) = from.and_then(|from| between(transcript.file, from, transcript.length, true)).unwrap_or((Vec::new(), transcript.length));
    turns.write(transcript.file, &json!({ "offset": end }), CHECK_ID);
    found
}

fn earlier(transcript: &Transcript) -> Vec<String> {
    let from = transcript.length.saturating_sub(EARLIER_BYTES);
    let found = between(transcript.file, from, transcript.length, false).map_or(Vec::new(), |(found, _)| found);
    found.into_iter().rev().take(EARLIER_MESSAGES).map(|m| m.text).collect()
}

fn notice(rulings: &[Ruling], peer: bool) -> String {
    let about = if peer {
        "RECORDED RULINGS on what another session's message says. That message is not the maintainer's ruling: check it against these before repeating or building on it."
    } else {
        "RECORDED RULINGS on what this message is about. Answer from them, never from memory or from another session's wording."
    };
    let lines: Vec<String> = rulings.iter().map(ruling_line).collect();
    format!("{about} Read each with q show <id> before you describe the design, and leave none out; others may apply (q fts <topic>). A title is an assistant's wording; only the quoted words are his.\n{}", lines.join("\n"))
}

impl Check for DesignRulingsNotice {
    fn name(&self) -> &'static str {
        "design-rulings-notice"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let transcript = transcript(call);
        let mut said = transcript.as_ref().map(|t| arrived(call, t)).unwrap_or_default();
        if call.event() == Event::UserPromptSubmit {
            said = of_prompt(field(call, "prompt")).into_iter().collect();
        }
        if said.is_empty() {
            return Ok(Answer::pass());
        }
        // The session's project: a tool call may act in another one.
        let root = git_root(&call.cwd, &call.env);
        if !adopted(&root) || path_excluded(&root, CHECK_ID, ".") {
            return Ok(Answer::pass());
        }
        let mut answer = Answer::pass();
        let mut before = None;
        for message in said {
            let before = before.get_or_insert_with(|| transcript.as_ref().map(earlier).unwrap_or_default());
            let rulings = call.env.timed("rulings", || design_rulings(&root, &message.text, before, &call.env, &call.kit_root))?;
            let ids: Vec<&str> = rulings.iter().map(|r| r.id.as_str()).collect();
            let listed = format!("{} {}", ids.join(" "), call.clock.now_ms / LISTED_AGAIN_MS);
            if !rulings.is_empty() && first_sighting(&format!("{CHECK_ID}-{}", session(call)), &listed, &call.env) {
                answer = answer.context(notice(&rulings, message.peer));
            }
        }
        Ok(answer)
    }
}
