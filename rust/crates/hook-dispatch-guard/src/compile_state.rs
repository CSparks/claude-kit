//! `dispatch-compile-state` (hooks/dispatch-compile-state.mjs): a writer brief into a Cargo checkout where another writer
//! is live, with no word on the compile state it leaves, is told to add one. A warning.

use kit_broker::slots::cargo_scope::has_tracked_cargo;

use crate::facts::Facts;
use crate::text::pattern;

pub(crate) const COMPILE_STATE_CHECK: &str = "dispatch-compile-state";

pub(crate) fn compile_state_warning(facts: &Facts) -> Option<String> {
    if !facts.writer() || facts.excluded(COMPILE_STATE_CHECK) {
        return None;
    }
    let writers = facts.live_writers().len();
    let carries_rule = pattern!(r"(?i)(?-u:\b)cargo(?:\.exe)?[{S}]+check(?-u:\b)|(?-u:\b)compil(?:e|es|ed|ing)(?-u:\b)").is_match(facts.prompt);
    // git is asked only when the answer can matter.
    if writers == 0 || carries_rule || !has_tracked_cargo(facts.target(), &facts.call.env) {
        return None;
    }
    Some(format!(
        "NOTE: {writers} other writer(s) are live in this checkout and this brief says nothing about the compile state (KIT-T1510): a crate left mid-edit and not compiling blocks their builds. Add \"end the turn with the crates you edited compiling (cargo check them)\"."
    ))
}
