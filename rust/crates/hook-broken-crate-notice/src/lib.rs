//! PostToolUse (every tool): tells the writer that last edited a crate marked broken that it does
//! (hooks/broken-crate-notice.mjs, KIT-T1245). The marker is written by crate-check when another writer's cargo check
//! fails in the crate; this delivers it to the writer named in it on that writer's next tool call, once per marker.
//! It starts no program and runs no build. The main thread is also told of its session's long build holds here
//! (KIT-T2339), on the call the event already makes.

mod long_hold;
mod untold;

use hook_core::{Answer, Call, Check, Verdict};
use hook_file_rules::broken_crates::{culprit_text, Markers};
use kit_base::paths;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::tool_writes::writer_id;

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
        let answer = self.broken(call, session, &agent)?;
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
        let told = untold::broken_for(&markers, &writer, call.clock.now_ms);
        if told.is_empty() {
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
        told.iter().for_each(|marker| markers.mark_told(marker, &writer));
        Ok(Answer::refuse(format!("\n{}\n{}", culprit_text(&told, call.clock.now_ms), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
