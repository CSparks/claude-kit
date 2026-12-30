//! Which published copy of the kit is live around a run that publishes. The run may be stopped before its command says so.

use std::sync::LazyLock;

use kit_base::published_link::current_sha;
use kit_base::runtime_path::runtime_root;
use kit_base::Env;
use regex::Regex;

/// Where `current` led when the run began.
pub struct Live(String);

fn named(sha: &str) -> &str {
    if sha.is_empty() { "no copy" } else { sha }
}

fn publishes(command: &str) -> bool {
    static PUBLISH: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"\bpublish:(?:runtime|back)\b|\bkit(?:\.exe)?["']?\s+publish\b|\b(?:runtime-publish|publish-runtime)\b"#).ok());
    PUBLISH.as_ref().is_some_and(|publish| publish.is_match(command))
}

impl Live {
    /// For a `command` that publishes.
    pub fn before(command: &str, env: &Env) -> Option<Live> {
        publishes(command).then(|| Live(current_sha(&runtime_root(env))))
    }

    /// The line that says what the run came to, read from `current` once its command is gone.
    pub fn after(&self, env: &Env) -> String {
        let now = current_sha(&runtime_root(env));
        if now == self.0 {
            format!("[builds] NOTHING WENT LIVE in this run: `current` leads to {}, as before it\n", named(&now))
        } else {
            format!("[builds] LIVE: `current` leads to {}; before this run it led to {}\n", named(&now), named(&self.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_publishes_is_known_by_its_command() {
        for command in ["npm run publish:runtime", "cd x && npm run -s publish:back 2>&1", "\"D:/k/bin/kit.exe\" publish --repo .", "bash scripts/publish-runtime --back"] {
            assert!(publishes(command), "{command}");
        }
        for command in ["cargo test -p kit-publish", "npm run publish:followup", "kit builds"] {
            assert!(!publishes(command), "{command}");
        }
    }
}
