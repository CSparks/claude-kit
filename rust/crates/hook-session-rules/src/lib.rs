//! What several session hooks share: ended workers' open work, framework drift, live progress, orphan shells, process
//! trees, other live sessions and the standing-rules block. One module per JavaScript file under `hooks/`.

pub mod blocks_hit;
pub mod framework_drift;
pub mod framework_map;
pub mod framework_pin;
pub mod git_answer;
pub mod handback;
pub mod handback_landed;
pub mod handback_queued;
pub mod live_sessions;
pub mod machine;
pub mod orphan_verify;
pub mod prior_work;
pub mod process_tree;
pub mod progress_store;
pub mod reap_notes;
pub mod reopened;
pub mod rule_block;
pub mod stuck_hooks;
pub mod successor;

/// What a call gives that the JavaScript read from its process: the environment and the folder the kit runs from.
#[derive(Clone, Copy)]
pub struct Host<'a> {
    pub env: &'a kit_base::Env,
    pub kit_root: &'a str,
}

/// The characters JavaScript's `\s` matches, for use inside a character class.
pub(crate) const JS_SPACE: &str = r"\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";
