//! The `background-run` check of the dispatch gate (hooks/dispatch-background-run.mjs).

use std::sync::LazyLock;

use regex::Regex;

use crate::js::{re, regex};

pub const BACKGROUND_RUN_CHECK: &str = "background-run";

const BACKGROUND: &str = "(?:in the background|in background|run_in_background|backgrounded?|background it)";
const CARGO_RUN: &str = r"cargo(?:\.exe)?\s+(?:run|test)\b";
const NEAR: &str = r"[^.\n]{0,100}";

static CARGO_IN_BACKGROUND: LazyLock<Regex> = LazyLock::new(|| regex(&format!("(?i){CARGO_RUN}{NEAR}{BACKGROUND}|{BACKGROUND}{NEAR}{CARGO_RUN}")));

pub fn background_run_block(prompt: &str, footer: &str) -> Option<String> {
    let built_exe = re!(r"(?i)\b(?:built|compiled)\s+(?:[\w-]+\s+){0,2}(?:exe|binary|executable|program)\b|\btarget[\\/](?:debug|release)[\\/][\w.-]+");
    let foreground_build = re!(r"(?i)--no-run\b|\bcargo(?:\.exe)?\s+build\b");
    if built_exe.is_match(prompt) || (foreground_build.is_match(prompt) && re!(r"(?i)\b(?:exe|executable|binary)\b").is_match(prompt)) {
        return None;
    }
    let text = re!(r"(?i)\b(?:never|don'?t|do not|must not|not)\b[^.\n]{0,100}").replace_all(prompt, " ");
    let starts = re!(r"(?i)\b(?:start|launch|run|kick off|spawn)\s+(?:it|the\s+(?:run|probe|game|app|server|binary|exe|program|capture))\b[^.\n]{0,40}\b(?:in the background|in background|run_in_background)\b");
    if !CARGO_IN_BACKGROUND.is_match(&text) && !starts.is_match(&text) {
        return None;
    }
    Some(
        [
            "BLOCKED: this brief tells the agent to run a program in the background without the built exe.",
            "  The broker-wait gate refuses `cargo run` and `cargo test` in the background, and a subagent cannot idle on a background job (KIT-D115).",
            "",
            "The one sanctioned long-run form (docs/wait-rule.md): build in the foreground (one call), copy the BUILT exe out of the build folder",
            "(target/run/<name>-<tag>.exe; Windows locks a running exe, so a run in place blocks every writer's rebuild), start the copy",
            "in the background, then end the turn; the orchestrator reads the result after the finish notice.",
            "Fix: name the built exe in the brief, for example \"build with cargo build, copy target/debug/<name>.exe to target/run/<name>-run1.exe, start the copy in the background and end your turn\".",
            "",
            footer,
        ]
        .join("\n"),
    )
}
