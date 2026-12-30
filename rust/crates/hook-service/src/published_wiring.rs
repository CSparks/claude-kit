//! Whether the `hooks/hooks.json` of a kit copy has every tool call judged and names only files the copy holds. A copy that
//! fails this would be published with no check running and nothing saying so. `hook-service --wiring <tree>` prints the faults.

use std::fs;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;
use serde_json::Value;

pub const WIRING: &str = "--wiring";
const HOOKS: &str = "hooks";
const FILE: &str = "hooks/hooks.json";
const WORKSPACE: &str = "rust/Cargo.toml";
const CLIENT: &str = "${CLAUDE_PLUGIN_ROOT}/bin/kit-hook";
/// The other way to have calls judged, as hooks.json names it: relative to the hooks folder.
const MODULE: &str = "./service-module/module.js";
const SCRIPT: &str = ".mjs";

fn fixed(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// The door of the hook service, which a line of type `http` posts to ([`crate::door`]).
static DOOR: LazyLock<Regex> = LazyLock::new(|| fixed(r"^http://127\.0\.0\.1:[0-9]+/claude/PreToolUse$"));
/// A file of the copy, named from the plugin's folder or, by way of the plugin's data folder, from the published copy.
static PLACES: LazyLock<[Regex; 2]> = LazyLock::new(|| [fixed(r#"\$\{CLAUDE_PLUGIN_ROOT\}/([^"'\s]+)"#), fixed(r#"claude-kit-runtime/current/([^"'\s]+)"#)]);
/// The hook scripts a launcher line runs, named after the launcher: `compat-run.mjs" pre-write.mjs`.
static LAUNCHED: LazyLock<Regex> = LazyLock::new(|| fixed(r#"compat-run\.mjs"?((?:\s+[^\s"']+)+)"#));

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn lines(groups: &Value) -> impl Iterator<Item = &Value> {
    items(groups).flat_map(|group| items(&group["hooks"]))
}

/// The modules. One that is no text is given as it stands, which names no file.
fn modules(wiring: &Value) -> impl Iterator<Item = String> + '_ {
    items(&wiring["modules"]).map(|path| path.as_str().map_or_else(|| path.to_string(), str::to_string))
}

/// Every path of the copy the wiring names, once each.
fn named(wiring: &Value) -> Vec<String> {
    let commands: Vec<&str> = wiring["hooks"].as_object().into_iter().flat_map(|events| events.values()).flat_map(lines).filter_map(|line| line["command"].as_str()).collect();
    let placed = |command: &'_ str| -> Vec<String> { PLACES.iter().flat_map(|place| place.captures_iter(command)).map(|found| found[1].to_string()).collect() };
    let launched = |command: &'_ str| -> Vec<String> {
        let words = LAUNCHED.captures(command).map_or_else(String::new, |found| found[1].to_string());
        words.split_whitespace().filter(|word| word.ends_with(SCRIPT)).map(|word| format!("{HOOKS}/{word}")).collect()
    };
    let all = modules(wiring)
        .map(|path| jspath::join(Style::Posix, &[HOOKS, &path]))
        .chain(commands.iter().flat_map(|command| placed(command)))
        .chain(commands.iter().flat_map(|command| launched(command)));
    let mut once: Vec<String> = Vec::new();
    for path in all {
        if !once.contains(&path) {
            once.push(path);
        }
    }
    once
}

/// The module, or a line whose failure refuses the call: with neither, a tool call that nothing judged would run.
fn judges_calls(wiring: &Value) -> bool {
    let asks = |line: &Value| line["command"] == CLIENT || line["url"].as_str().is_some_and(|url| DOOR.is_match(url));
    modules(wiring).any(|path| path == MODULE) || lines(&wiring["hooks"]["PreToolUse"]).any(|line| asks(line) && line["onFailure"] == "block")
}

fn exists(tree: &str, path: &str) -> bool {
    fs::exists(format!("{tree}/{path}")).unwrap_or(false)
}

/// One line for each fault, judged once the programs are built; none for a tree that lacks a Rust workspace or a hooks.json.
pub fn faults(tree: &str) -> Vec<String> {
    if ![WORKSPACE, FILE].iter().all(|file| exists(tree, file)) {
        return Vec::new();
    }
    let read = fs::read(format!("{tree}/{FILE}")).map_err(|error| error.to_string());
    let wiring: Value = match read.and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string())) {
        Ok(wiring) => wiring,
        Err(error) => return vec![format!("{FILE} cannot be read ({error})")],
    };
    let unjudged = (!judges_calls(&wiring))
        .then(|| format!("{FILE} does not load {MODULE}, and has no PreToolUse line that runs {CLIENT} or posts to the door of the hook service and refuses the call when it fails"));
    // A program is named without the extension its file has on Windows.
    let gone = named(&wiring).into_iter().filter(|path| !exists(tree, path) && !exists(tree, &format!("{path}.exe")));
    unjudged.into_iter().chain(gone.map(|path| format!("{FILE} names {path}, which the copy does not hold"))).collect()
}
