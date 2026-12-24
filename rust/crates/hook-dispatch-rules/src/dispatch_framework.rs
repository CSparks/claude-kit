//! The `framework-checked` check of the dispatch and plan-exit gates (hooks/dispatch-framework.mjs).

use kit_base::jstext;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::frameworks::framework_first::{crate_index_file, crate_names, framework_citation_ok, framework_first_message, geometry_words, FirstMessage};
use kit_store::frameworks::frameworks::{frameworks_for, Framework};
use kit_store::tickets::gate_tokens::FRAMEWORK_CHECKED;

use crate::context::{frameworks_dir, Dispatch};
use crate::dispatch_rulings::is_design_dispatch;
use crate::js::first;

pub const FRAMEWORK_CHECK: &str = "framework-checked";
const WRITING_JOBS: [&str; 5] = ["build", "fix", "greenfield", "targeted-change", "refactor"];

/// The frameworks `root` uses whose crate index exists, each with that file.
pub fn crate_indexed_frameworks(root: &str, kit_root: &str) -> Vec<(Framework, String)> {
    frameworks_for(root, &frameworks_dir(kit_root)).into_iter().filter_map(|framework| crate_index_file(root, &framework).map(|file| (framework, file))).collect()
}

pub fn framework_first_block(root: &str, subject: &str, text: &str, footer: &str, matched: &[String], kit_root: &str) -> Option<String> {
    let found = FRAMEWORK_CHECKED.regex().and_then(|r| r.captures(text));
    let said = found.as_ref().and_then(|c| c.get(1)).map_or("", |m| jstext::trim(m.as_str()));
    for (framework, file) in crate_indexed_frameworks(root, kit_root) {
        let names = crate_names(&file);
        if !framework_citation_ok(said, &names) {
            return Some(framework_first_message(&FirstMessage { subject, framework: &framework, names: &names, said, footer, matched }));
        }
    }
    None
}

/// A job that writes code, briefed with ground, edge or marking words, is judged like a plan brief.
fn geometry_work(call: &Dispatch) -> Vec<String> {
    let agent = Some(jstext::trim(first(call.input, &["subagent_type", "agent_type", "task_name"]))).filter(|a| !a.is_empty()).unwrap_or("(default)");
    if !WRITING_JOBS.contains(&call.job().as_str()) || read_only_dispatch(&call.definitions(), call.root, agent, call.prompt) {
        return Vec::new();
    }
    geometry_words(&format!("{}\n{}", call.prompt, call.description()))
}

pub fn framework_block(call: &Dispatch, footer: &str) -> Option<String> {
    let tree = call.tree_or_root();
    if is_design_dispatch(call) {
        return framework_first_block(&tree, "plan or design brief", call.prompt, footer, &[], call.kit_root);
    }
    let matched = geometry_work(call);
    if matched.is_empty() {
        return None;
    }
    framework_first_block(&tree, "build or fix brief", call.prompt, footer, &matched, call.kit_root)
}
