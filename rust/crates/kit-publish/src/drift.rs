//! Whether sessions would keep old text after a publish. Claude Code loads agents, skills, commands and hook lines from its
//! own copy of the plugin, which it renews when the plugin's version changes and at no other time.

use std::fs;

use kit_base::Env;
use serde_json::Value;

use crate::children::git;
use crate::places::join;

const PLUGIN: &str = "claude-kit@claude-kit";
const PLUGIN_PATHS: [&str; 5] = ["agents", "skills", "commands", "hooks/hooks.json", ".claude-plugin"];
const CLAUDE_MANIFEST: &str = ".claude-plugin/plugin.json";
const CODEX_MANIFEST: &str = ".codex-plugin/plugin.json";
const LISTED_FILES: usize = 8;

/// The plugin as this machine has it installed.
pub struct Installed {
    version: String,
    commit: String,
}

/// The record in ~/.claude/plugins/installed_plugins.json; none when there is none, or none that names a commit.
pub fn installed(env: &Env) -> Option<Installed> {
    let file = join(&[&env.home_dir(), ".claude", "plugins", "installed_plugins.json"]);
    let all: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let held = &all.get("plugins").unwrap_or(&all)[PLUGIN];
    let record = held.get(0).unwrap_or(held);
    let text = |key: &str| record[key].as_str().filter(|text| !text.is_empty()).map(str::to_string);
    Some(Installed { version: text("version")?, commit: text("gitCommitSha")? })
}

/// What stops a publish and what only deserves a line.
#[derive(Debug, Default, PartialEq)]
pub struct Check {
    pub refuse: Vec<String>,
    pub warn: Vec<String>,
}

/// The version of a manifest in the committed tree, none when HEAD holds no such file.
fn version(repo: &str, manifest: &str, env: &Env) -> Option<String> {
    let manifest: Value = serde_json::from_str(&git(repo, &["show", &format!("HEAD:{manifest}")], env).ok()?).ok()?;
    Some(manifest["version"].as_str().unwrap_or("undefined").to_string())
}

/// Judged on the committed tree, the one a publish exports.
pub fn check(repo: &str, installed: Option<&Installed>, env: &Env) -> Check {
    let mut check = Check::default();
    let claude = version(repo, CLAUDE_MANIFEST, env);
    let codex = version(repo, CODEX_MANIFEST, env);
    if let Some(codex) = codex.filter(|codex| Some(codex) != claude.as_ref()) {
        let claude = claude.as_deref().unwrap_or("null");
        check.refuse.push(format!("{CLAUDE_MANIFEST} is {claude} and {CODEX_MANIFEST} is {codex}: bump both to the same version."));
    }
    let Some(installed) = installed.filter(|installed| claude.as_ref() == Some(&installed.version)) else { return check };
    if git(repo, &["cat-file", "-e", &format!("{}^{{commit}}", installed.commit)], env).is_err() {
        check.warn.push(format!("the plugin cache was copied at {}, a commit this repo does not hold, so agent/skill/command drift cannot be checked.", installed.commit));
        return check;
    }
    let mut args = vec!["diff", "--name-only", &installed.commit, "HEAD", "--"];
    args.extend(PLUGIN_PATHS);
    let changed = match git(repo, &args, env) {
        Ok(changed) => changed,
        Err(why) => {
            check.warn.push(format!("agent/skill/command drift cannot be checked: {why}"));
            return check;
        }
    };
    let changed: Vec<&str> = changed.split('\n').map(str::trim).filter(|line| !line.is_empty()).collect();
    if !changed.is_empty() {
        let more = if changed.len() > LISTED_FILES { ", ..." } else { "" };
        let listed = changed[..changed.len().min(LISTED_FILES)].join(", ") + more;
        check.refuse.push(format!(
            "{} agent/skill/command/hook file(s) changed since the plugin cache was copied, under plugin version {}, so sessions would keep the old text: {listed}. Bump the version in both {CLAUDE_MANIFEST} and {CODEX_MANIFEST}, commit, then publish.",
            changed.len(),
            installed.version,
        ));
    }
    check
}
