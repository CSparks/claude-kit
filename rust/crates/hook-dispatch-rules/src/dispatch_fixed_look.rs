//! The `fixed-look` check of the dispatch gate (hooks/dispatch-fixed-look.mjs): a writer's brief whose `[paths:]` touch
//! files a decision fixes the look of names that decision. Only declared paths are compared, never the brief's words.

use kit_base::jstext;
use kit_store::config::{fixed_looks, FixedLook};
use kit_store::dispatch::dispatch_broker::declared_paths;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::frameworks::path_overlap::same_files;

use crate::context::Dispatch;
use crate::js::{first, regex};

pub const FIXED_LOOK_CHECK: &str = "fixed-look";

fn names(brief: &str, id: &str) -> bool {
    regex(&format!(r"(?-u:\b){id}(?-u:\b)")).is_match(brief)
}

pub fn fixed_look_block(call: &Dispatch, footer: &str) -> Option<String> {
    let tree = call.target_root();
    let paths = declared_paths(call.prompt, &tree)?;
    let missed: Vec<FixedLook> =
        fixed_looks(&tree).into_iter().filter(|look| same_files(&paths, &look.paths) && !names(call.prompt, &look.id)).collect();
    let agent = Some(jstext::trim(first(call.input, &["subagent_type", "agent_type", "task_name"]))).filter(|a| !a.is_empty()).unwrap_or("(default)");
    if missed.is_empty() || read_only_dispatch(&call.definitions(), call.root, agent, call.prompt) {
        return None;
    }
    let mut lines = vec![
        "BLOCKED: this brief changes files whose look a decision fixes, and it does not name that decision (KIT-D237).".to_string(),
        format!("  agent: {agent}   tree: {tree}"),
    ];
    lines.extend(missed.iter().map(|look| format!("  {} fixes the look of: {}", look.id, look.paths.join(", "))));
    lines.extend([
        String::new(),
        "Read each (q show <id>), then say in the brief what the fixed look is, with the id, and that the agent keeps it.".to_string(),
        "Work that seems to need another look stops there: the question goes to the maintainer before anything is built.".to_string(),
        String::new(),
        footer.to_string(),
    ]);
    Some(lines.join("\n"))
}
