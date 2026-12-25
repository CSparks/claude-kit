//! Stop, a rider of flush (hooks/asked-gate.mjs): a recorded question of this session that ends the turn with no
//! answer attached holds the stop once, with the command that attaches it. The transcript is read first, so a message
//! typed during the turn is recorded before the check.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::asked_notice::{pending_notice, AskedRecord};
use hook_reply_rules::asked_page::write_page;
use hook_reply_rules::asked_scan::{scan_transcript, Scan};
use hook_reply_rules::asked_store::{add_question, asked_dir, open_for, Record};
use hook_reply_rules::project_name::project_name_for;
use hook_reply_rules::stop::{field, session, set};
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::registry::{read_registry, registry_path};

pub const CHECK: &dyn Check = &AskedGate;

const CHECK_ID: &str = "asked-answer";

pub struct AskedGate;

impl Check for AskedGate {
    fn name(&self) -> &'static str {
        "asked-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        let excluded = !root.is_empty() && call.adopted() && call.excluded(CHECK_ID, ".");
        if set(call, "stop_hook_active") || !call.agent().is_empty() || excluded {
            return Ok(Answer::pass());
        }
        let dir = asked_dir(&call.env);
        let session = session(call);
        let transcript = field(call, "transcript_path");
        if !transcript.is_empty() && is_local(transcript, Style::native()) {
            let place = Some(root.as_str()).filter(|r| !r.is_empty()).unwrap_or(&call.cwd);
            let project = project_name_for(place, &read_registry(&registry_path(&call.env)));
            let scan = Scan { dir: &dir, file: transcript, session, project: &project };
            let captured = scan_transcript(&scan, call.clock.now_ms, &mut |question| add_question(&dir, question, call.clock.now_ms));
            if let Some(error) = captured.error {
                return Err(error.into());
            }
            if !captured.made.is_empty() {
                write_page(&dir, &call.env)?;
            }
        }
        let open = open_for(&dir, session);
        let ids: Vec<&str> = open.iter().map(|r| r.id.as_str()).collect();
        if open.is_empty() || !first_sighting(&format!("asked-{session}"), &ids.join(","), &call.env) {
            return Ok(Answer::pass());
        }
        let notices: Vec<AskedRecord> = open.iter().map(Record::notice).collect();
        Ok(Answer::refuse(format!("\n{}\n{}", pending_notice(&notices), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
