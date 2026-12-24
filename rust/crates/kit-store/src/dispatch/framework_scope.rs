//! Which decisions and stores belong to the framework rather than to one game (hooks/lib/framework-scope.mjs).

use std::sync::LazyLock;

use regex::Regex;

use crate::registry::{project_ai_dirs, Registry};

pub const FRAMEWORK_PROJECT: &str = "rapid-game";

static FRAMEWORK_CONCERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i-u)\b(?:rapid-game|framework|shared crates?|rg-[a-z]+)\b").expect("fixed pattern")
});

/// Does the decision settle a framework concern.
pub fn is_framework_decision(title: &str, summary: &str) -> bool {
    FRAMEWORK_CONCERN.is_match(&format!("{title} {summary}"))
}

/// The framework project's `.ai` store directory, or empty.
pub fn framework_ai_dir(reg: &Registry) -> String {
    project_ai_dirs(reg).into_iter().find(|(name, _)| name == FRAMEWORK_PROJECT).map(|(_, dir)| dir).unwrap_or_default()
}

/// Is `root` a game using rapid-game.
pub fn consumes_framework(root: &str) -> bool {
    todo!()
}

/// Does `root` carry the framework store: its id key is the framework project's.
pub fn is_framework_store(root: &str, reg: &Registry) -> bool {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framework_concerns_are_named_in_title_or_summary() {
        assert!(is_framework_decision("Shared crate layout", ""));
        assert!(is_framework_decision("", "moves into rg-mesh"));
        assert!(!is_framework_decision("Road widths", "frameworks vary"));
    }
}
