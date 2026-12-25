//! A kit script run from the published runtime that writes only the kit's own store. A name alone proves nothing: the
//! script must resolve, links followed, to exactly `<runtime>/<published copy>/scripts/<name>`.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{basename, dirname, resolve, Style};
use kit_base::runtime_path::{is_sealed_copy_name, runtime_root};
use kit_base::Env;
use regex::Regex;

use super::guard::relative;
use crate::lands_outside_repo::real_path;
use crate::shell_segments::to_path;

const SCRIPTS_DIR: &str = "scripts";
const CURRENT_COPY: &str = "current";

/// Matched against ASCII-lowered names.
static KIT_STORE_SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:model-refresh|job-capability|t|cap|rem|q|asked|gate-strictness|index-tickets|triage)\.mjs$")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// The name is one of the runtime scripts that write the kit store only.
pub fn is_kit_store_script(name: &str) -> bool {
    KIT_STORE_SCRIPT.is_match(&name.to_ascii_lowercase())
}

fn with_home(word: &str, env: &Env) -> String {
    let rest = ["~", "$HOME", "${HOME}"]
        .iter()
        .find_map(|prefix| word.strip_prefix(prefix).filter(|r| r.is_empty() || r.starts_with(['\\', '/'])));
    match rest {
        Some(rest) => {
            let home = env.non_empty("HOME").map_or_else(|| env.home_dir(), str::to_string);
            format!("{home}{rest}")
        }
        None => word.to_string(),
    }
}

/// `word` is a node script path as written, relative to `cwd`.
pub fn is_kit_runtime_script(word: &str, cwd: &str, env: &Env) -> bool {
    let style = Style::native();
    let written = with_home(word, env);
    if written.is_empty() || written.contains(['$', '`', '*', '?', '%', '{', '}']) {
        return false;
    }
    if !is_kit_store_script(basename(style, &written)) {
        return false;
    }
    let file = resolve(style, cwd, &[&to_path(&written, env)]);
    if basename(style, &dirname(style, &file)) != SCRIPTS_DIR || !Path::new(&file).exists() {
        return false;
    }
    let rel = relative(&real_path(cwd, &runtime_root(env)), &real_path(cwd, &file));
    let parts: Vec<&str> = rel.split(style.sep()).collect();
    let [copy, folder, name] = parts[..] else { return false };
    folder == SCRIPTS_DIR && is_kit_store_script(name) && (is_sealed_copy_name(copy) || copy == CURRENT_COPY)
}
