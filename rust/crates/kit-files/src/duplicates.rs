//! `duplicates <folder>`: the scan for copied code, jscpd over one folder with its report printed. Exit 0 at or under the
//! threshold, 1 over it, 2 when it did not run.

use std::sync::LazyLock;

use kit_base::exec::node_cli;
use kit_base::jspath::slashed;
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{jstext, local_files, paths};
use kit_store::command::{Answer, Call, FAILED, MISUSED};
use kit_store::config::legacy_dir;
use kit_store::exclusions::load_ignore_config;
use regex::Regex;

use crate::on_disk::relative;
use crate::refused;

const NODE: &str = "node";
const THRESHOLD_PCT: &str = "5";
const MIN_LINES: &str = "8";
const MIN_TOKENS: &str = "50";
/// The keys of the exclusion file that name what this scan leaves out.
const EXCLUSION_KEYS: [&str; 3] = ["duplication", "*", "all"];
const BUILD_FOLDERS: [&str; 6] = ["node_modules", "dist", "build", "target", ".venv", "vendor"];
const OTHER_FOLDERS: [&str; 2] = ["venv", ".git"];
/// Data and documents repeat themselves by nature.
const DATA_ENDINGS: [&str; 9] = ["lock", "sum", "json", "md", "yaml", "yml", "xml", "csv", "txt"];

/// Over the threshold jscpd also throws, and its stack is no part of the finding.
static STACK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s+at |^Error: ").expect("a fixed pattern"));
static FINDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)duplicated lines|clone found").expect("a fixed pattern"));

/// What a scan of the project at `root` leaves out. An exclusion is written from the root; jscpd matches it at any depth.
fn left_out(root: &str) -> Vec<String> {
    let (legacy, listed) = (legacy_dir(root), load_ignore_config(root));
    let folders = BUILD_FOLDERS.into_iter().chain(OTHER_FOLDERS).chain(Some(legacy.as_str()).filter(|legacy| !legacy.is_empty()));
    let excluded = EXCLUSION_KEYS.iter().filter_map(|key| listed.iter().find(|(name, _)| name == key)).flat_map(|(_, globs)| globs);
    let anywhere = |glob: &String| {
        let glob = glob.strip_prefix("./").or_else(|| glob.strip_prefix('/')).unwrap_or(glob);
        format!("**/{}", glob.strip_prefix("**/").unwrap_or(glob))
    };
    let mut globs: Vec<String> = folders.map(|folder| format!("**/{folder}/**")).collect();
    globs.extend(DATA_ENDINGS.iter().map(|ending| format!("**/*.{ending}")));
    globs.extend(excluded.map(anywhere));
    globs
}

fn not_run(why: String) -> Answer {
    refused(MISUSED, format!("duplicates: {why}\n"))
}

fn scan(call: &Call, folder: &str, tool: &str) -> Answer {
    let root = paths::project_root(folder);
    // jscpd reads a path with backslashes as a pattern that no file matches.
    let below = Some(slashed(&relative(&root, folder))).filter(|below| !below.is_empty()).unwrap_or_else(|| ".".to_string());
    if let Some(skipped) = below.split('/').find(|part| BUILD_FOLDERS.contains(part)) {
        return not_run(format!("{folder} lies in a {skipped} folder, which the scan leaves out"));
    }
    let ignored = left_out(&root).join(",");
    let args = [tool, "--threshold", THRESHOLD_PCT, "--min-lines", MIN_LINES, "--min-tokens", MIN_TOKENS, "--reporters", "consoleFull", "--ignore", &ignored, &below];
    let mut env = call.env.clone();
    env.set("FORCE_COLOR", "0");
    let ran = run_program(&Program { program: NODE, args: &args, cwd: &root, env: &env, stdin: None, limit_ms: None });
    let printed = [ran.stdout, ran.stderr].concat();
    let printed = String::from_utf8_lossy(&printed);
    let report = printed.split('\n').filter(|line| !STACK.is_match(line)).collect::<Vec<_>>().join("\n");
    let report = jstext::trim(&report);
    let is_over = match ran.ending {
        Ending::Exited(Some(0)) => false,
        Ending::Exited(Some(_)) if FINDING.is_match(report) => true,
        Ending::Exited(Some(code)) => return not_run(format!("jscpd did not finish (exit {code})\n{report}")),
        Ending::Exited(None) | Ending::TimedOut => return not_run(format!("jscpd did not finish (it was ended)\n{report}")),
        Ending::NotStarted(why) => return not_run(format!("{NODE}, which runs jscpd, did not start ({why})")),
    };
    let report = if report.is_empty() { "no duplicated blocks found" } else { report };
    let place = if is_over { "over" } else { "within" };
    Answer { stdout: format!("{report}\nduplicates: {place} the {THRESHOLD_PCT}% threshold ({folder})\n"), code: if is_over { FAILED } else { 0 }, ..Answer::default() }
}

pub fn run(call: &Call) -> Option<Answer> {
    let [named] = call.args.as_slice() else { return Some(refused(MISUSED, "usage: duplicates <folder>\n".to_string())) };
    if named.starts_with('-') {
        return Some(refused(MISUSED, "usage: duplicates <folder>\n".to_string()));
    }
    let folder = call.resolve(named);
    if !local_files::is_dir(&folder) {
        return Some(not_run(format!("{folder} is no folder")));
    }
    let Some(tool) = node_cli("jscpd", &folder, &call.env) else {
        return Some(not_run("jscpd is not installed (install: npm install -g jscpd)".to_string()));
    };
    Some(scan(call, &folder, &tool))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn build_folders_data_the_legacy_folder_and_listed_files_are_left_out() {
        let dir = TempDir::new("duplicates");
        dir.write(".ai/config.yml", "legacy_dir: old\n");
        dir.write(".claude-kit-ignore.yaml", "duplication:\n  - src/gen/**\n\"*\":\n  - \"**/fixtures/*.ts\"\nfile-length:\n  - src/big.ts\n");
        let globs = left_out(&dir.path(""));
        for glob in ["**/node_modules/**", "**/old/**", "**/*.json", "**/src/gen/**", "**/fixtures/*.ts"] {
            assert!(globs.iter().any(|left| left == glob), "{glob}: {globs:?}");
        }
        assert!(!globs.iter().any(|glob| glob.contains("big.ts")));
    }
}
