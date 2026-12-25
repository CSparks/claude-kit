//! Open items of every project on the machine, the most first (lib/orient/scope-summary.mjs).

use kit_base::Env;
use kit_store::cache::{open_counts, Unavailable};
use kit_store::tickets::js_text::locale_compare;

const SHOWN: usize = 6;

pub fn summary(mut counts: Vec<(String, usize)>) -> String {
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| locale_compare(&a.0, &b.0)));
    let mut parts: Vec<String> = counts.iter().take(SHOWN).map(|(scope, count)| format!("{scope}:{count}")).collect();
    if let Some(folded) = counts.get(SHOWN..).filter(|folded| !folded.is_empty()) {
        parts.push(format!("+{} more scopes ({} open)", folded.len(), folded.iter().map(|(_, count)| count).sum::<usize>()));
    }
    parts.join("  ")
}

/// The line, or `None` when nothing is open anywhere.
pub fn line(env: &Env) -> Result<Option<String>, Unavailable> {
    let counts = open_counts(env)?;
    Ok((!counts.is_empty()).then(|| format!("  by scope: {}", summary(counts))))
}
