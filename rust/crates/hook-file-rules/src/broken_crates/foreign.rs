//! Tests that cannot compile where they were checked. Cargo gives a path dependency outside the workspace of the command
//! none of its dev-dependencies, so a failure of such a crate's tests says nothing about the crate. Its library is
//! compiled the same from anywhere.

use std::fs;
use std::path::Path;

use kit_base::jspath::{join, Style};

use crate::crate_checks::crate_dir_of;
use crate::pattern::{lazy, slashed};

const MANIFEST: &str = "Cargo.toml";
const LOCK: &str = "/cargo.lock";

fn lower(path: &str) -> String {
    slashed(path).trim_end_matches('/').to_lowercase()
}

/// The root of the workspace a check ran in, which its scope holds the lock file of. `None` when cargo's metadata could
/// not be read.
fn ran_in(scope: &[String]) -> Option<String> {
    scope.iter().find_map(|entry| lower(entry).strip_suffix(LOCK).map(str::to_string))
}

fn manifest_of(dir: &str) -> Option<String> {
    fs::read(join(Style::native(), &[dir, MANIFEST])).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The root of the workspace `crate_dir` lies in: the nearest folder whose manifest opens one.
fn own_root(crate_dir: &str) -> Option<String> {
    let opens = |dir: &Path| manifest_of(&dir.to_string_lossy()).is_some_and(|text| lazy!(r"(?m)^{S}*\[workspace[\].]").is_match(&text));
    Path::new(crate_dir).ancestors().find(|dir| opens(dir)).map(|dir| lower(&dir.to_string_lossy()))
}

/// Whether every target of `crate_dir` that failed is a test, an example or a benchmark.
fn only_tests_failed(output: &str, crate_dir: &str) -> bool {
    let Some(text) = manifest_of(crate_dir) else { return false };
    let Some(name) = lazy!(r#"(?m)^{S}*name{S}*={S}*"([^"]+)""#).captures(&text) else { return false };
    let failed = lazy!(r"could not compile `([^`]+)`(?: \(([^)]*)\))?");
    let targets: Vec<&str> = failed.captures_iter(output).filter(|c| c[1] == name[1]).map(|c| c.get(2).map_or("", |target| target.as_str())).collect();
    let takes_dev_dependencies = |target: &&str| target.ends_with(" test") || ["test ", "example ", "bench "].iter().any(|kind| target.starts_with(kind));
    !targets.is_empty() && targets.iter().all(takes_dev_dependencies)
}

/// Of the files and the crate folders a failed check names, those its failure speaks for.
pub fn judged(output: &str, scope: &[String], files: Vec<String>, crates: Vec<String>) -> (Vec<String>, Vec<String>) {
    let Some(here) = ran_in(scope) else { return (files, crates) };
    let speaks_for = |dir: &str| own_root(dir).is_none_or(|own| own == here) || !only_tests_failed(output, dir);
    let files = files.into_iter().filter(|file| speaks_for(&crate_dir_of(file))).collect();
    (files, crates.into_iter().filter(|dir| speaks_for(dir)).collect())
}

#[cfg(test)]
mod tests {
    use hook_core::testing::TempDir;

    use super::*;

    const FAILED: &str = "error[E0432]: unresolved import `rg_shot`\n --> tests/saves.rs:1:5\n";

    /// A game whose framework is a workspace of its own, and what a check that failed on `targets` of the framework's
    /// crate leaves to judge when it ran in `from`.
    fn left(from: &str, targets: &[&str]) -> (usize, usize) {
        let temp = TempDir::new("foreign-tests");
        temp.write("game/Cargo.toml", "[workspace]\nmembers = [\"play\"]\n");
        temp.write("game/framework/Cargo.toml", "[workspace.package]\nversion = \"1.0.0\"\n\n[workspace]\nmembers = [\"screens\"]\n");
        temp.write("game/framework/screens/Cargo.toml", "[package]\nname = \"screens\"\n");
        temp.write("game/framework/screens/tests/saves.rs", "t");
        let ended: Vec<String> = targets.iter().map(|target| format!("error: could not compile `screens`{target} due to 1 previous error\n")).collect();
        let scope = [temp.path("game/framework/screens"), temp.path(&format!("{from}/Cargo.toml")), temp.path(&format!("{from}/Cargo.lock"))];
        let (files, crates) = judged(
            &format!("{FAILED}{}", ended.concat()),
            &scope,
            vec![temp.path("game/framework/screens/tests/saves.rs")],
            vec![temp.path("game/framework/screens")],
        );
        (files.len(), crates.len())
    }

    #[test]
    fn a_crates_tests_are_judged_only_from_its_own_workspace() {
        for tests in [&[" (lib test)"][..], &[" (test \"saves\")", " (example \"menu\")"]] {
            assert_eq!(left("game", tests), (0, 0), "{tests:?}");
            assert_eq!(left("game/framework", tests), (1, 1), "{tests:?}");
        }
    }

    #[test]
    fn a_library_is_judged_from_any_workspace() {
        for targets in [&[" (lib)"][..], &[" (lib test)", " (lib)"], &[""]] {
            assert_eq!(left("game", targets), (1, 1), "{targets:?}");
        }
    }

    #[test]
    fn a_check_of_an_unknown_workspace_is_judged() {
        let crates = vec!["C:/nowhere/a".to_string()];
        assert_eq!(judged(FAILED, &["C:/nowhere".to_string()], Vec::new(), crates.clone()), (Vec::new(), crates));
    }
}
