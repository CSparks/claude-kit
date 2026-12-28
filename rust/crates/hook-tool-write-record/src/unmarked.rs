//! The log line of an edit that landed with no mark left, so a build may have started before it: how often that happens says
//! whether the mark lasts long enough (`kit_broker::slots::admitted_edit`).

use hook_core::{Answer, Call};
use kit_base::jspath::{self, Style};
use kit_base::Clock;
use kit_broker::slots::build_log::{self, build_of};
use kit_broker::slots::build_write_hold::{compiling_holds, landed_unmarked, HoldContext};
use kit_broker::slots::iso_time::iso_string;
use kit_store::exclusions::path_excluded;
use serde_json::{json, Value};

/// The write guard, which marks no edit of a file it is kept from.
const GUARD: &str = "checkout-holder";
/// The check a failed log write is reported under.
const LOG_CHECK: &str = "edit-wait-log";

/// Logs `writer`'s edit of `file`, `rel` in the repository `root`, when no mark stands for it. The answer carries a write that
/// failed.
pub fn log_if_unmarked(call: &Call, root: &str, rel: &str, file: &str, writer: &str, at: HoldContext) -> Answer {
    if path_excluded(root, GUARD, file) || !landed_unmarked(file, writer, at) {
        return Answer::pass();
    }
    let now = Clock::system().now_ms;
    let build = compiling_holds(file, None, at).ok().and_then(|holds| holds.first().map(build_of));
    let record = json!({
        "kind": "edit", "id": format!("{now}-{}", std::process::id()), "event": "end", "end": iso_string(now), "outcome": "landed without a mark",
        "project": jspath::basename(Style::native(), root), "tree": root, "session": call.payload.session_id(), "agent": call.agent(), "file": rel,
        "kit": jspath::basename(Style::native(), &call.kit_root), "build": build,
    });
    let Value::Object(record) = record else { unreachable!("an object was written") };
    match build_log::append(&call.env, now, record) {
        Ok(()) => Answer::pass(),
        Err(error) => Answer::pass().fault(LOG_CHECK, error),
    }
}
