//! The folder an index stands for: the name of its file, and whether the folder is temporary (scripts/code-index-roots.mjs).

use kit_base::jspath::Style;
use kit_base::{local_files, Env};

use crate::ctx::join;

const TEMP_VARIABLES: [&str; 3] = ["TEMP", "TMP", "TMPDIR"];
/// The folders a kit check copies the kit to.
const VERIFY_DIRS: [&str; 2] = [".verify-", ".kit-verify-"];
const CACHE_ENV: &str = "CLAUDE_KIT_CODE_INDEX_DIR";

fn is_sep(c: char) -> bool {
    matches!(c, '/' | '\\')
}

/// The real path, lower-cased where the file system ignores case.
pub(super) fn canonical(path: &str) -> String {
    let real = local_files::real(path).unwrap_or_else(|| path.to_string());
    if cfg!(windows) { real.to_lowercase() } else { real }
}

/// The index file's name without `.db`.
pub fn index_key(root: &str) -> String {
    let slug: String = canonical(root).chars().map(|c| if matches!(c, ':' | '\\' | '/' | ' ') { '-' } else { c }).collect();
    match slug.trim_start_matches('-') {
        "" => "root".to_string(),
        key => key.to_string(),
    }
}

pub fn has_own_cache_dir(env: &Env) -> bool {
    env.non_empty(CACHE_ENV).is_some()
}

pub fn cache_dir(env: &Env) -> String {
    env.non_empty(CACHE_ENV).map_or_else(|| join(&[&env.home_dir(), ".claude", "cache", "code-index"]), str::to_string)
}

/// Every place this machine keeps temporary files; a drive or file system root is never one.
fn temporary_dirs(env: &Env) -> Vec<String> {
    let system = if cfg!(windows) { join(&[&env.home_dir(), "AppData", "Local", "Temp"]) } else { "/tmp".to_string() };
    let named = TEMP_VARIABLES.iter().filter_map(|name| env.non_empty(name)).map(str::to_string);
    [env.temp_dir(), system]
        .into_iter()
        .chain(named)
        .map(|dir| canonical(&dir).trim_end_matches(is_sep).to_string())
        .filter(|dir| !dir.is_empty() && !dir.ends_with(':'))
        .collect()
}

/// No index is written for one.
pub fn is_temporary(root: &str, env: &Env) -> bool {
    let real = canonical(root);
    let is_verify = real.split(is_sep).skip(1).any(|part| VERIFY_DIRS.iter().any(|dir| part.starts_with(dir)));
    let sep = Style::native().sep();
    is_verify || temporary_dirs(env).iter().any(|dir| real.strip_prefix(dir.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(sep)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_in_the_temp_folder_is_temporary_and_a_checkout_is_not() {
        let env = Env::from_process();
        assert!(is_temporary(&env.temp_dir(), &env));
        assert!(!is_temporary(env!("CARGO_MANIFEST_DIR"), &env));
    }

    #[test]
    #[cfg(windows)]
    fn a_key_spells_the_path() {
        assert_eq!(index_key("Q:\\No Such\\Dir"), "q--no-such-dir");
    }
}
