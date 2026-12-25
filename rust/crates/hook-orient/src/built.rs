//! Tickets still `todo` or `doing` whose History records landed commits (`builtButUnticked` of scripts/landed.mjs).

use kit_base::Env;
use kit_store::cache::{landed_and_open, Unavailable};

use crate::clip;
use crate::decision_facts::scope;

const SHOWN: usize = 5;
const TITLE_CLIP: usize = 120;

pub fn lines(env: &Env, root: &str) -> Result<Vec<String>, Unavailable> {
    let found = landed_and_open(env, &scope(root))?;
    let mut lines: Vec<String> = found
        .iter()
        .take(SHOWN)
        .map(|t| format!("    [{}] {} built-but-unticked ({} landed commits) — {}", t.status, t.id, t.commits, clip(&t.title, TITLE_CLIP)))
        .collect();
    if found.len() > SHOWN {
        lines.push(format!("    +{} more built-but-unticked — q show <id> prints LANDED COMMITS", found.len() - SHOWN));
    }
    Ok(lines)
}
