//! The `prior-work-checked` check of the dispatch gate (hooks/dispatch-prior-work.mjs).

use kit_base::jstext;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::tickets::gate_tokens::PRIOR_WORK_CHECKED;

use crate::context::Dispatch;
use crate::dispatch_worker::worker_paths;
use crate::js::first;

pub const PRIOR_WORK_CHECK: &str = "prior-work-checked";
const WRITING_JOBS: [&str; 6] = ["build", "fix", "refactor", "targeted-change", "wiring", "greenfield"];

/// `priorWorkLines(priorWork(tree, { paths }))` of hooks/lib/prior-work.mjs, which is not this crate's (its twin is
/// `hook_session_rules::prior_work`): the printable lines of the untracked source files and stashes under `paths`
/// (`None`: every path), empty when there are none. The hook passes them in.
pub type PriorWorkLines<'a> = &'a dyn Fn(&str, Option<&[String]>) -> Vec<String>;

pub fn prior_work_block(call: &Dispatch, prior_work: PriorWorkLines, footer: &str) -> Option<String> {
    if PRIOR_WORK_CHECKED.is_in(call.prompt) || !WRITING_JOBS.contains(&call.job().as_str()) {
        return None;
    }
    let agent = Some(jstext::trim(first(call.input, &["subagent_type", "agent_type", "task_name"]))).filter(|a| !a.is_empty()).unwrap_or("(default)");
    if read_only_dispatch(&call.definitions(), call.root, agent, call.prompt) {
        return None;
    }
    let tree = call.target_root();
    let found = prior_work(&tree, worker_paths(call.prompt, &tree).as_deref());
    if found.is_empty() {
        return None;
    }
    let mut lines = vec![
        "BLOCKED: this build or fix brief names no prior-work check, and earlier uncommitted work sits in the paths it touches (KIT-T1553).".to_string(),
        format!("  agent: {agent}   tree: {tree}"),
    ];
    lines.extend(found);
    lines.extend([
        String::new(),
        "An untracked file is earlier work, possibly a switched-off feature, not another writer's to leave alone: an agent that never opened one built the same rule twice.".to_string(),
        "Read each stash (git stash show -p) and untracked file, decide use, merge or report, and tell the agent which one holds what it needs.".to_string(),
        format!("Fix: add {} to the brief.", PRIOR_WORK_CHECKED.form),
        String::new(),
        footer.to_string(),
    ]);
    Some(lines.join("\n"))
}
