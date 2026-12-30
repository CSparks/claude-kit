//! Which project a verb answers for (`resolveScope`, scripts/q-scope-flag.mjs).

use std::path::Path;

use kit_base::jstext::trim;
use kit_base::local_path::LocalPath;
use kit_base::paths::store_root;
use kit_store::tickets::id_utils::read_id_config;

use crate::ctx::{join, Ctx};
use crate::{project, Stop};

const EVERY_PROJECT: &str = "all";

/// The id key of the project around `root`; "" outside every project.
fn own(root: &LocalPath) -> String {
    store_root(root.as_str()).map(|root| read_id_config(Path::new(&join(&[&root, ".ai"]))).key).unwrap_or_default()
}

/// The id key a word names: none is the caller's project, `all` is "", which stands for every project.
pub fn resolve(word: Option<&str>, root: &LocalPath) -> String {
    match trim(word.unwrap_or_default()) {
        "" => own(root),
        word if word.eq_ignore_ascii_case(EVERY_PROJECT) => String::new(),
        word => word.to_uppercase(),
    }
}

/// `--scope <key>` and `--project <name>` taken out of the words and put behind them as the scope word.
pub fn placed_last(ctx: &Ctx, args: &[String]) -> Result<Vec<String>, Stop> {
    let mut kept = Vec::new();
    let mut scope = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let inline = ["--scope", "--project"].into_iter().find_map(|flag| Some((flag, arg.strip_prefix(flag)?.strip_prefix('=')?)));
        let (flag, value) = match (inline, arg.as_str()) {
            (Some((flag, value)), _) => (flag, Some(value)),
            (None, "--scope" | "--project") => (arg.as_str(), args.next().map(String::as_str)),
            _ => {
                kept.push(arg.clone());
                continue;
            }
        };
        let value = value.filter(|value| !value.is_empty()).ok_or_else(|| Stop::message(format!("{flag} takes a value")))?;
        scope = Some(if flag == "--project" { project::scope(ctx, value)? } else { value.to_string() });
    }
    kept.extend(scope);
    Ok(kept)
}
