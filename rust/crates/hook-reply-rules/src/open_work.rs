//! The signed work a session may not go idle on (hooks/lib/open-work.mjs).

/// The `loop_rulings` of `.ai/config.yml` still in force.
pub fn open_loops(_root: &str) -> Vec<String> {
    todo!()
}

/// True when his message tells the session to stop or pause.
pub fn told_to_stop(_text: &str) -> bool {
    todo!()
}
