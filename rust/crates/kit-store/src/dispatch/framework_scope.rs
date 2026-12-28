//! Which decisions and stores belong to the framework rather than to one game (hooks/lib/framework-scope.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use regex::Regex;

use crate::framework_store::keyed_root;
use crate::frameworks::frameworks::frameworks_for;
use crate::registry::{project_ai_dirs, Registry};
use crate::tickets::id_utils::read_id_config;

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

/// Is `root` a game using rapid-game; the contracts are read from `<kit_root>/frameworks`.
pub fn consumes_framework(root: &str, kit_root: &str) -> bool {
    let contracts = jspath::join(Style::native(), &[kit_root, "frameworks"]);
    frameworks_for(root, &contracts).iter().any(|f| f.name.as_deref() == Some(FRAMEWORK_PROJECT))
}

/// Does `root` carry the framework store: the id key of the store read for it is the framework project's.
pub fn is_framework_store(root: &str, reg: &Registry, env: &Env) -> bool {
    let ai_dir = framework_ai_dir(reg);
    if root.is_empty() || ai_dir.is_empty() {
        return false;
    }
    let framework = read_id_config(Path::new(&ai_dir)).key;
    !framework.is_empty() && read_id_config(&Path::new(&keyed_root(root, env)).join(".ai")).key == framework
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
