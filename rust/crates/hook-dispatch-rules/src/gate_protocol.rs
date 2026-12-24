//! Every requirement and accepted tag form of the gates a session meets before its first call to a gated tool
//! (hooks/lib/gate-protocol.mjs). `q gates <gate>` prints [`gate_text`].

mod gates;
mod text;

pub use gates::{gates, Gate, GateCheck, Protocol};
pub use text::{gate_digest, gate_text};

pub const LADDER_CHECK: &str = "dispatch-ladder";
pub const COLD_BUILD_CHECK: &str = "cold-worktree-build";
pub const SHARED_TREE_CHECK: &str = "shared-tree-dispatch";
pub const RECOMMENDATION_CHECK: &str = "question-recommendation";
pub const PROSE_ASK_CHECK: &str = "prose-ask";
pub const SOURCE_SHELL_CHECK: &str = "source-shell-write";

pub const REPLY_DRY_RUN: &str = "q gates reply --draft <reply.txt> [--transcript <file>]";
pub const AGENT_DRY_RUN: &str = "q gates agent --draft <file.json>";
pub const SUBAGENT_CLAIM_RULE: &str = "a subagent's claim is verified in source (a file:line read) before it becomes a question to the maintainer (KIT-T1215)";

pub const GATE_NAMES: [&str; 5] = ["agent", "plan", "question", "source", "reply"];

pub fn gate_names() -> &'static [&'static str] {
    &GATE_NAMES
}
