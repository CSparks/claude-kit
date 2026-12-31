//! PostToolUse (every tool): tells the writer that last edited a crate marked broken that it does
//! (hooks/broken-crate-notice.mjs, KIT-T1245). The marker is written by crate-check when another writer's cargo check
//! fails in the crate; this delivers it to the writer named in it on that writer's next tool call, once per marker.
//! It starts no program and runs no build. The main thread is also told of its session's long build holds here
//! (KIT-T2339), a writer that creates a source file how to compile it before linking it (KIT-T2533), and one that
//! changes a signature still called elsewhere who calls it (KIT-T2535), and one that creates a file deriving an engine
//! type which import it lacks (KIT-T2536), and one that edits a shared crate or links a file of it that the crate is
//! unchecked (KIT-T2557), and one that names an item its file does not import (KIT-T2653), on the call the event already
//! makes.

mod arguments;
mod claims;
mod derives;
mod long_hold;
mod signature;
pub mod unbound;
mod unchecked;
mod unlanded;
mod unlinked;
mod untold;

use hook_core::{Answer, Call, Check, Verdict};
use hook_file_rules::broken_crates::{anothers_text, culprit_text, Markers};
use kit_base::paths;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::tickets::js_text::date_parse;
use kit_store::tool_writes::writer_id;

/// A refusal this long before the first failing check is part of the change that broke the crate.
const BEFORE_BREAK_MS: i64 = 15 * 60 * 1000;

pub const CHECK: &dyn Check = &BrokenCrateNotice;

const CHECK_ID: &str = "crate-check";

pub struct BrokenCrateNotice;

impl Check for BrokenCrateNotice {
    fn name(&self) -> &'static str {
        "broken-crate-notice"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let session = call.payload.session_id();
        if session.is_empty() {
            return Ok(Answer::pass());
        }
        let agent = call.agent();
        let held = (agent.is_empty() && !call.time_is_up()).then(|| long_hold::take(&call.env, session)).flatten();
        let mut answer = self.broken(call, session, &agent)?;
        for note in [unlinked::note, derives::note, claims::note, unchecked::note] {
            if let Some(text) = note(call).filter(|_| !call.time_is_up()) {
                answer = answer.context(text);
            }
        }
        Ok(match held {
            Some(text) => answer.context(text),
            None => answer,
        })
    }
}

impl BrokenCrateNotice {
    fn broken(&self, call: &Call, session: &str, agent: &str) -> Verdict {
        let writer = writer_id(session, agent);
        let markers = Markers::of(&call.env);
        // The markers are read first: with none for this writer, the repo is not looked for.
        let mine = untold::marks_of(&markers, &writer, call.clock.now_ms);
        if mine.is_empty() {
            return Ok(Answer::pass());
        }
        let root = paths::git_root(call.work_dir(), &call.env);
        if !paths::adopted(&root) || path_excluded(&root, CHECK_ID, &root) {
            return Ok(Answer::pass());
        }
        // Past the limit nobody reads the answer, so the marker stays to be told on a later call.
        if call.time_is_up() {
            return Ok(Answer::pass());
        }
        let transcript = call.transcript();
        let mut due = Vec::new();
        let (mut dropped, mut anothers) = (Vec::new(), Vec::new());
        for marker in mine {
            let since = date_parse(&marker.since).unwrap_or(call.clock.now_ms);
            let lost = unlanded::of(&transcript, &marker.crate_dir, since - BEFORE_BREAK_MS);
            // Told once of the break, and once more for each later refusal.
            let refusal = (!lost.files.is_empty()).then(|| format!("{writer}@{}", lost.latest));
            let heard = |key: &str| marker.told.iter().any(|told| told == key);
            if heard(&writer) && refusal.as_deref().is_none_or(heard) {
                continue;
            }
            markers.mark_told(&marker, &writer);
            if let Some(key) = &refusal {
                markers.mark_told(&marker, key);
                dropped.push(format!("Edits of yours that did not land (refused, or dropped when a message arrived); send each again if the change still needs it: {}", lost.files.join(", ")));
            }
            // An edit of its own that never landed can be the cause wherever the error shows.
            if marker.is_anothers(&writer) && refusal.is_none() {
                anothers.push(anothers_text(&marker));
            } else {
                due.push(marker);
            }
        }
        if due.is_empty() {
            return Ok(if anothers.is_empty() { Answer::pass() } else { Answer::pass().context(anothers.join("\n")) });
        }
        dropped.append(&mut anothers);
        dropped.insert(0, culprit_text(&due, call.clock.now_ms));
        Ok(Answer::refuse(format!("\n{}\n{}", dropped.join("\n"), exclude_footer(CHECK_ID, &transcript))))
    }
}
