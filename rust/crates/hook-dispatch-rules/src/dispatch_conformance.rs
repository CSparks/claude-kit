//! The `conformance-named` check of the dispatch gate (hooks/dispatch-conformance.mjs).

use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::frameworks::frameworks::{frameworks_for, Framework};
use kit_store::tickets::gate_tokens::CONFORMANCE_NOT_AFFECTED;

use crate::context::{frameworks_dir, Dispatch};
use crate::dispatch_lessons::{is_patch_worker, lessons_work};

pub const CONFORMANCE_CHECK: &str = "conformance-named";

/// The test names the check matches.
pub fn conformance_tests(frameworks: &[Framework]) -> Vec<String> {
    frameworks.iter().filter_map(|f| f.conformance.clone()).filter(|c| !c.is_empty()).collect()
}

pub fn conformance_tests_for(root: &str, kit_root: &str) -> Vec<String> {
    conformance_tests(&frameworks_for(root, &frameworks_dir(kit_root)))
}

pub fn conformance_block(call: &Dispatch, footer: &str) -> Option<String> {
    let kind = call.agent_type();
    if !is_patch_worker(kind) && read_only_dispatch(&call.definitions(), call.root, kind, call.prompt) {
        return None;
    }
    if !lessons_work(call.prompt) {
        return None;
    }
    let tests = conformance_tests(&call.frameworks(&call.tree_or_root()));
    let lead = tests.first()?;
    if CONFORMANCE_NOT_AFFECTED.is_in(call.prompt) || tests.iter().any(|t| call.prompt.contains(t.as_str())) {
        return None;
    }
    Some(
        [
            "BLOCKED: this brief touches rendering, performance, assets or streaming, and the framework ships a conformance test.".to_string(),
            format!("  agent: {}   conformance test: {}", if kind.is_empty() { "(default)" } else { kind }, tests.join(", ")),
            String::new(),
            "The test pins the framework defaults every game must keep (backend, pools, pooled uploads, upload cap, stream lead).".to_string(),
            "Make it part of the acceptance, and run it before reporting done.".to_string(),
            String::new(),
            format!("Fix: name {lead} in the brief, or add [conformance: not affected: <why>] when the work cannot move a default."),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
