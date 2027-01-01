//! PreToolUse (Bash|PowerShell): `claims --release` is the main thread's verb (hooks/claims-release-gate.mjs,
//! KIT-T1287). A subagent's release is refused; the main thread's plain call is stamped. Anyone's plain
//! `claims --done <file>` passes as written and its caller is recorded; a `--done` written any other way is refused. A
//! subagent's command that runs a kit hook entry point is refused too (KIT-T1357).
//!
//! A command with no `claims`, `release` or script name in it leaves before any file access.

use std::borrow::Cow;

use hook_core::{Answer, Call, Check, Verdict};
use kit_store::exclusions::exclude_footer;
use serde_json::Value;

pub mod done_call;
mod entries;
mod heredocs;
mod plain_line;
mod release_match;
pub mod stamp;

use entries::{entry_named, hook_run, names_entry, spawns_entry};
use plain_line::holds_control;
use release_match::{mentions_release, names_done, names_release, release_target};
use stamp::{carries_stamp, issue_stamp, stamped_command};

pub const CHECK: &dyn Check = &ClaimsReleaseGate;

pub struct ClaimsReleaseGate;

const CHECK_ID: &str = "claims-release";
const HOOK_RUN_CHECK: &str = "hook-entry-run";
const NOTE_WORDING: &str = "A note, search or commit message that only mentions these words is refused too, since what a line runs cannot be told from its quotes: word it differently (\"the file release\", \"the release of an agent\"), or put a commit message in a file.";

/// The command lower-cased with the marks a shell drops inside a word taken out, for the first look.
fn plain(command: &str) -> Cow<'_, str> {
    let lower = command.to_ascii_lowercase();
    if !lower.contains(['"', '\'', '`', '^', '\\']) {
        return Cow::Owned(lower);
    }
    Cow::Owned(lower.replace(['"', '\'', '`', '^', '\\'], ""))
}

fn release_block(transcript: &str) -> String {
    format!(
        "\nBLOCKED: `claims --release` is the main thread's verb (KIT-T1287): a subagent cannot declare another agent dead.\nRaise it to the main thread, naming the agent id and why its claims should go.\n{NOTE_WORDING}\n{}",
        exclude_footer(CHECK_ID, transcript)
    )
}

fn hook_block(command: &str, transcript: &str) -> String {
    let footer = exclude_footer(HOOK_RUN_CHECK, transcript);
    let name = entry_named(command).unwrap_or("<name>.mjs");
    let test = format!("hooks/{}.test.mjs", name.strip_suffix(".mjs").unwrap_or(name));
    format!(
        "\nBLOCKED: this command runs a kit hook entry point (KIT-T1357); only the harness runs hooks.\nInstead, run its test file by name: `node {test} > <scratchpad>/<name>.txt 2>&1`, then Read that file; the test spawns the hook against throwaway state (CLAUDE_KIT_HOLDERS_DIR, CLAUDE_KIT_TURN_STATE). To see a block's text, add an assertion to that test or import the hooks/lib function that builds it (KIT-T1650); to read a gate's verdict on a live call, raise it to the main thread.\nWhy: a hook takes its stdin as the harness's payload, so a subagent that feeds one acts with the harness's authority (a made-up TaskStop releases another agent's claims).\n{footer}"
    )
}

fn spawn_block(script: &str, transcript: &str) -> String {
    format!(
        "\nBLOCKED: this command runs {script}, a script whose code spawns a kit hook entry point (KIT-T1357, KIT-T2018); only the harness and test files run hooks.\nInstead, put the run in the hook's test file (`node hooks/<name>.test.mjs > <scratchpad>/<name>.txt 2>&1`, then Read it), or import the hooks/lib function that builds what you want to measure.\nWhy: a hook takes its stdin as the harness's payload, so a script that feeds one acts with the harness's authority.\n{}",
        exclude_footer(HOOK_RUN_CHECK, transcript)
    )
}

fn caller<'a>(call: &'a Call, agent: &'a str) -> done_call::Caller<'a> {
    done_call::Caller { session: call.payload.session_id(), agent, call: call.payload.tool_use_id() }
}

/// A plain `--done` passes untouched with its caller on record. One written any other way is refused: unrecorded, it would
/// spend the record another writer's call left.
fn done(call: &Call, agent: &str) -> Verdict {
    let Some(files) = done_call::plain_done(call.payload.command(), call.payload.tool_name()) else {
        if !gated(call, CHECK_ID) {
            return Ok(Answer::pass());
        }
        return Ok(Answer::refuse(format!(
            "\nBLOCKED: `claims --done` runs only as a command of its own (KIT-T2567).\nSend it alone, the files written out and nothing else on the line: claims --done <file> [<file> ...]\n{NOTE_WORDING}\n{}",
            exclude_footer(CHECK_ID, &call.transcript())
        )));
    };
    let cwd = call.payload.cwd();
    let cwd = if cwd.is_empty() { &call.cwd } else { cwd };
    done_call::record(&files, cwd, &caller(call, agent), &call.env, call.clock.now_ms)?;
    Ok(Answer::pass())
}

/// Whether the repo takes `check`: adopted and not excluding its own root.
fn gated(call: &Call, check: &str) -> bool {
    call.adopted() && !call.excluded(check, &call.root())
}

/// The refusal of a raw command that names a release or a hook entry beside a control character. It is not parsed: no
/// reading of it is known to be the shell's.
fn control_refusal(call: &Call, command: &str, seen: &str) -> Option<String> {
    if !holds_control(command) {
        return None;
    }
    let named = [(mentions_release(seen), CHECK_ID), (names_entry(seen), HOOK_RUN_CHECK)];
    let (_, check) = named.into_iter().find(|(is_named, check)| *is_named && gated(call, check))?;
    Some(format!(
        "\nBLOCKED: this command names a release of files or a kit hook entry point and holds a control character, so what the shell makes of it is not known.\nSend it again without the control character; lines end in a newline alone, with no carriage return.\n{}",
        exclude_footer(check, &call.transcript())
    ))
}

/// Whether the command holds a `$'...'` string, whose escapes may write a name its text does not show.
fn may_spell(command: &str) -> bool {
    command.contains("$'")
}

fn subagent(call: &Call, command: &str, seen: &str) -> Answer {
    let tool = call.payload.tool_name();
    let release = seen.contains("release") || seen.contains("claims");
    if release && names_release(command, tool) && gated(call, CHECK_ID) {
        return Answer::refuse(release_block(&call.transcript()));
    }
    if (seen.contains("mjs") || may_spell(command)) && hook_run(command, tool) && gated(call, HOOK_RUN_CHECK) {
        return Answer::refuse(hook_block(command, &call.transcript()));
    }
    if seen.contains("js") || may_spell(command) {
        let cwd = call.payload.cwd();
        let cwd = if cwd.is_empty() { &call.cwd } else { cwd };
        if let Some(script) = spawns_entry(command, tool, cwd) {
            if gated(call, HOOK_RUN_CHECK) {
                return Answer::refuse(spawn_block(&script, &call.transcript()));
            }
        }
    }
    Answer::pass()
}

impl Check for ClaimsReleaseGate {
    fn name(&self) -> &'static str {
        "claims-release-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    /// A `--done` another check refused never runs, so its record goes.
    fn call_refused(&self, call: &Call) {
        if done_call::plain_done(call.payload.command(), call.payload.tool_name()).is_some() {
            done_call::forget(&caller(call, &call.agent()), &call.env);
        }
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        let seen = plain(command);
        if !["release", "claims", "js"].iter().any(|word| seen.contains(word)) && !may_spell(command) {
            return Ok(Answer::pass());
        }
        if let Some(refusal) = control_refusal(call, command, &seen) {
            return Ok(Answer::refuse(refusal));
        }
        let agent = call.agent();
        if !agent.is_empty() {
            let answer = subagent(call, command, &seen);
            if answer.refusal.is_some() {
                return Ok(answer);
            }
        }
        let tool = call.payload.tool_name();
        if seen.contains("claims") && seen.contains("done") && names_done(command, tool) {
            return done(call, &agent);
        }
        // `--release` is stamped for the main thread alone.
        if !(agent.is_empty() && seen.contains("claims") && seen.contains("release")) {
            return Ok(Answer::pass());
        }
        let id = release_target(command, tool);
        if id.is_empty() || carries_stamp(command, tool, &id, &call.env, call.clock.now_ms) {
            return Ok(Answer::pass());
        }
        let nonce = issue_stamp(&id, &call.env, call.clock.now_ms)?;
        let mut input = call.payload.written_input().clone();
        input.insert("command".into(), Value::String(stamped_command(call.payload.written_command(), tool, &nonce)));
        Ok(Answer::pass().change_input(input))
    }
}
