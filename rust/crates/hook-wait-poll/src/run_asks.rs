//! `builds --result` on a run that has not ended: an agent asks once, then hands off (KIT-T2393). A run that has
//! ended always answers.

use std::borrow::Cow;
use std::sync::LazyLock;

use hook_core::Call;
use kit_broker::builds::detached_run::locate_run;
use kit_shell::data_command::is_data_command;
use kit_shell::lead_command_walk::nested_segments;
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::{segments, shell_of_tool, shell_tokens};
use regex::Regex;
use serde_json::Value;

use crate::pattern;

const RUNNING: &str = "running";

static RESULT_ASK: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\s;&|(])builds(?:\.cmd|\.mjs)?\s+--result\s+(run-[0-9A-Za-z_-]+)"));

/// Quoted text run by a program that the shared reading does not follow: at the end of a pipe or a here-string, as the
/// argument of `watch` or `cmd`, or out of a file or a variable.
static INTO_A_SHELL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?i)<<<|(?:^|[\n;&|(])\s*(?:[\w./-]+\s+)*?(?:watch|cmd(?:\.exe)?)\s",
        // A script written in the same call, and a variable that holds the text.
        r#"|(?:^|[\n;&|(])\s*(?:(?:bash|sh|source|\.)\s+[^-<\s]|(?:export\s+)?\w+=["'])"#,
        r"|\|&?\s*(?:[\w.-]+\s+)*?(?:\S*/)?(?:bash|sh|zsh|dash|pwsh|powershell|iex|invoke-expression|xargs|cmd)(?:\.exe)?(?:$|[\s;&|)])"
    ))
});

static TEXT_OPENS: LazyLock<Regex> = LazyLock::new(|| pattern(r#""\$\(\s*cat\s+<<\s*'([0-9A-Za-z_]+)'[ \t]*\r?\n"#));

fn asked_in(text: &str) -> Option<String> {
    Some(RESULT_ASK.captures(text)?[1].to_string())
}

/// `command` without the bodies of `<tool> "$(cat <<'EOF'` where the tool takes text as data. Within double quotes the
/// shared reading keeps such a body, and one apostrophe in it makes the whole line ambiguous.
fn without_quoted_text(command: &str) -> Cow<'_, str> {
    let Some(opened) = TEXT_OPENS.captures(command) else { return command.into() };
    let (whole, word) = (opened.get(0).expect("the match"), &opened[1]);
    let words: Vec<&str> = command[..whole.start()].rsplit(['\n', ';', '&', '|']).next().unwrap_or("").split_whitespace().collect();
    let body = &command[whole.end()..];
    let ends = body.split_inclusive('\n').scan(0, |at, line| Some((std::mem::replace(at, *at + line.len()), line))).find(|(_, line)| line.trim_end_matches(['\r', '\n']) == word);
    match ends {
        Some((at, line)) if is_data_command(&words) => format!("{}{}", &command[..whole.start()], without_quoted_text(&format!("\"$({}", &body[at + line.len()..]))).into(),
        _ => command.into(),
    }
}

/// The run `command` asks about where a shell runs the ask: a quoted argument or a heredoc of data only names it
/// (KIT-T2664). Text whose quoting or runner cannot be read counts as run.
fn asked_run(command: &str, shell: &str) -> Option<String> {
    let named = asked_in(command)?;
    if INTO_A_SHELL.is_match(command) {
        return Some(named);
    }
    let command = &without_quoted_text(command);
    if segments(command, shell).ambiguous() {
        return asked_in(command);
    }
    nested_segments(command, shell).iter().find_map(|segment| {
        let unquoted = || shell_tokens(&segment.text).into_iter().filter(|word| !word.contains(['"', '\''])).collect::<Vec<_>>().join(" ");
        if segment.cut { asked_in(&segment.text) } else { asked_in(&unquoted()) }
    })
}

/// The run the call asks about, while its record says it is running.
pub fn open_run(call: &Call) -> Option<String> {
    let command = call.payload.command();
    let shell = shell_of_tool(call.payload.tool_name());
    let id = asked_run(command, shell)?;
    let env = &call.env;
    let cwd = command_cwd(command, &call.cwd, None, shell, env);
    let (record, _) = locate_run(&cwd, &id, env);
    record.filter(|record| record["status"] == RUNNING).map(|_| id)
}

/// Counts the ask in `state`; the refusal from the second one on.
pub fn ask(state: &mut Value, run: &str) -> Option<String> {
    let count = state["asks"][run].as_i64().unwrap_or(0) + 1;
    state["asks"][run] = count.into();
    (count > 1).then(|| format!("BLOCKED: {run} has not ended. Write your handoff naming it and end; the orchestrator resumes you when the run ends."))
}
