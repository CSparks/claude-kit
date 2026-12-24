//! The signed work a session may not go idle on (hooks/lib/open-work.mjs): the loop rulings of `.ai/config.yml` that
//! are still in force.

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::dispatch::superseded_decisions::superseded_ids;

use crate::js::pattern;
use crate::stop_rules_config::loop_rulings;

/// True when his message tells the session to stop or pause.
pub fn told_to_stop(text: &str) -> bool {
    let said = jstext::trim(text);
    let told = pattern!(r"(?i)^\s*(?:ok(?:ay)?,?\s+)?(?:please\s+)?(?:stop|pause|halt)\b|\b(?:you can|please) (?:stop|pause)\b|\bstop (?:the loop|now|here)\b");
    let negated = pattern!(r"(?i)\b(?:don'?t|do not|never|not|no)\s+(?:\w+\s+)?(?:stop|pause|halt)");
    told.is_match(said) && !negated.is_match(said) && !pattern!(r"\?\s*$").is_match(said)
}

/// `(file name, text)` of every decision; none when one cannot be read.
fn decisions(root: &str) -> Vec<(String, String)> {
    let dir = jspath::join(Style::native(), &[root, ".ai", "decisions"]);
    let read = || -> std::io::Result<Vec<(String, String)>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") {
                let bytes = std::fs::read(jspath::join(Style::native(), &[&dir, &name]))?;
                found.push((name, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
        found.sort_by(|a, b| jstext::cmp_utf16(&a.0, &b.0));
        Ok(found)
    };
    read().unwrap_or_default()
}

/// The `loop_rulings` of `.ai/config.yml` still in force: a decision of that id exists and none supersedes it whole.
pub fn open_loops(root: &str) -> Vec<String> {
    let mut wanted = loop_rulings(root);
    if wanted.is_empty() {
        return wanted;
    }
    let decisions = decisions(root);
    let texts: Vec<String> = decisions.iter().map(|(_, text)| text.clone()).collect();
    let retired = superseded_ids(&texts);
    let present = |id: &str| decisions.iter().any(|(file, _)| file.starts_with(&format!("{id}-")) || *file == format!("{id}.md"));
    wanted.retain(|id| present(id) && !retired.contains(id));
    wanted
}
