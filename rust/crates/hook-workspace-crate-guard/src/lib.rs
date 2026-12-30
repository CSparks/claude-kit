//! PostToolUse (Write|Edit): an advisory (hooks/workspace-crate-guard.mjs). A file written in a crate a Cargo
//! workspace takes as a member, with no build target yet, stops every cargo command in the workspace. It matters only
//! below a folder holding a `Cargo.toml`; it starts nothing on any other path.
//!
//! When the write was the crate's own manifest the target is the next call, and the advice says only that.

use std::fs;
use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use hook_file_rules::crate_folder_gate::{crate_batch, is_workspace, list_of, matching, CrateBatch, MANIFEST};
use kit_base::jspath::{self, Style};
use kit_base::{local_files, paths};
use kit_store::exclusions::{exclude_footer, path_excluded};
use regex::Regex;
use serde_json::Value;

pub const CHECK: &dyn Check = &WorkspaceCrateGuard;

const CHECK_ID: &str = "crate-target";
const DEFAULT_TARGETS: [&str; 2] = ["src/lib.rs", "src/main.rs"];

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static DECLARED_PATH: LazyLock<Regex> = LazyLock::new(|| rx(r#"^\s*path\s*=\s*(?:"([^"']+)"|'([^"']+)')"#));
static TARGET_TABLE: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*(?:\[lib\]|\[\[bin\]\])\s*(?:#.*)?$"));

pub struct WorkspaceCrateGuard;

impl Check for WorkspaceCrateGuard {
    fn name(&self) -> &'static str {
        "workspace-crate-guard"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let file = ["file_path", "path"].iter().find_map(|key| input.get(*key).and_then(Value::as_str).filter(|f| !f.is_empty())).unwrap_or("");
        let Some(missing) = missing_target(file) else { return Ok(Answer::pass()) };
        let mut root = paths::git_root_of_file(file, &call.env);
        if root.is_empty() {
            root = paths::project_root(&jspath::dirname(Style::native(), file));
        }
        if path_excluded(&root, CHECK_ID, file) {
            return Ok(Answer::pass());
        }
        let Missing { crate_dir, member, workspace } = missing;
        let advice = match crate_batch(file, &crate_dir) {
            CrateBatch::InProgress => format!(
                "WORKSPACE CRATE GUARD (advisory): {crate_dir} has its manifest and no target yet: write its src/lib.rs (or src/main.rs) as the next call."
            ),
            CrateBatch::LeftBroken => format!(
                "WORKSPACE CRATE GUARD (advisory): {crate_dir} is a member of the Cargo workspace {workspace} (members = \"{member}\") but has no src/lib.rs, src/main.rs or declared [lib]/[[bin]] target.\nEvery cargo command in the workspace fails to load until the target exists, for every writer sharing the tree: write the crate's src/lib.rs (or src/main.rs) stub now."
            ),
        };
        Ok(Answer::pass().context(format!("{advice}\n{}", exclude_footer(CHECK_ID, &call.transcript()))))
    }
}

struct Missing {
    crate_dir: String,
    member: String,
    workspace: String,
}

fn has_target(crate_dir: &str, manifest: &str) -> bool {
    let is_file = |relative: &str| local_files::is_file(&jspath::resolve(Style::native(), crate_dir, &[relative]));
    if DEFAULT_TARGETS.iter().any(|target| is_file(target)) {
        return true;
    }
    let bins = fs::read_dir(jspath::join(Style::native(), &[crate_dir, "src/bin"]));
    let auto_bin = bins.into_iter().flatten().flatten().any(|entry| {
        let path = entry.path();
        if path.is_file() { path.extension().is_some_and(|ext| ext == "rs") } else { path.join("main.rs").is_file() }
    });
    let mut in_target = false;
    auto_bin
        || manifest.lines().any(|line| {
            if line.trim_start().starts_with('[') {
                in_target = TARGET_TABLE.is_match(line);
                return false;
            }
            in_target && DECLARED_PATH.captures(line).and_then(|m| m.get(1).or_else(|| m.get(2))).is_some_and(|path| is_file(path.as_str()))
        })
}

/// The nearest crate above `file`, when its workspace takes it as a member and it has no target.
fn missing_target(file: &str) -> Option<Missing> {
    let style = Style::native();
    if !jspath::is_absolute(style, file) || !kit_base::local_path::is_local(&jspath::resolve(style, file, &["."]), style) {
        return None;
    }
    let mut found: Option<(String, String)> = None;
    let mut dir = jspath::dirname(style, &jspath::resolve(style, file, &["."]));
    loop {
        let manifest = jspath::join(style, &[&dir, MANIFEST]);
        if let Ok(bytes) = local_files::read(&manifest) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            match &found {
                None if is_workspace(&text) => return None,
                None => found = Some((dir.clone(), text)),
                Some((crate_dir, crate_text)) if is_workspace(&text) => {
                    let rel = jspath::slashed(&jspath::relative(style, &dir, crate_dir));
                    let members = list_of(&text, "members");
                    let member = matching(&members, &rel)?.to_string();
                    let excluded = matching(&list_of(&text, "exclude"), &rel).is_some();
                    return (!excluded && !has_target(crate_dir, crate_text)).then(|| Missing { crate_dir: crate_dir.clone(), member, workspace: manifest });
                }
                Some(_) => {}
            }
        }
        let parent = jspath::dirname(style, &dir);
        if parent == dir {
            return None;
        }
        dir = parent;
    }
}
