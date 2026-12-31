//! PreToolUse (Read|Bash|PowerShell): the third time an agent waits on a build by re-reading a task output file or by a
//! sleep/check loop, it is refused; the first two warn on stderr (hooks/wait-poll.mjs, KIT-T355).

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jstext;
use kit_broker::slots::wait_limits::{HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S};
use kit_shell::command_leads::without_data_segment_arguments;
use kit_shell::shell_segments::{segments, to_path};
use kit_store::exclusions::{exclude_footer, marker_excluded_lines};
use kit_store::questions::orphan_shells::exited;
use regex::Regex;
use serde_json::{json, Value};

mod run_asks;

pub const CHECK: &dyn Check = &WaitPoll;

const CHECK_ID: &str = "wait-poll";
const FREE_READS: i64 = 2;
const BLOCK_AT: i64 = 3;
const SHOWN_UNITS: usize = 100;

static TASK_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.output$"));
static BUILD_FILE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)\.output(?-u:\b)|\.log(?-u:\b)|[\\/]tasks[\\/]|(?-u:\b)target[\\/]|(?-u:\b)build[\\/]|(?-u:\b)npm-debug|\.out(?-u:\b)")
});
static FINISH_LOG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)target[\\/]broker[\\/]finished\.log"));
static READ_CMD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:cat|tail|head|type|get-content|gc|less|more)$"));
static SLEEP_CMD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?im)(?:^|[;&|({]|(?-u:\b)(?:do|then|else)\s)\s*(?:sleep|start-sleep)(?-u:\b)"));
static SLEEP_WITH_TIME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:sleep|start-sleep)\s+[0-9A-Za-z_.:]+"));
static CHECK_CMD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i)(?-u:\b)(?:tail|cat|head|ls|stat|wc|grep|get-content|gc|test|type)(?-u:\b)|\[\s+(?:!\s+)?-[fsde](?-u:\b)|(?-u:\b)test-path(?-u:\b)")
});

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

pub struct WaitPoll;

fn norm(call: &Call, path: &str) -> String {
    to_path(path, &call.env).replace('\\', "/")
}

fn unquote(word: &str) -> &str {
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    word.strip_suffix(['"', '\'']).unwrap_or(word)
}

fn unique(paths: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for path in paths {
        if !seen.contains(&path) {
            seen.push(path);
        }
    }
    seen
}

/// The task output files a call reads.
fn output_reads(call: &Call) -> Vec<String> {
    if call.payload.tool_name().eq_ignore_ascii_case("read") {
        let file = call.payload.file_path();
        return if TASK_OUTPUT.is_match(file) { vec![norm(call, file)] } else { Vec::new() };
    }
    let command = call.payload.command();
    // Every branch below needs a task output path in the command.
    if !command.to_ascii_lowercase().contains(".output") {
        return Vec::new();
    }
    let parts = segments(command, "");
    if parts.ambiguous() {
        // With ambiguous quoting every task output path beside a read command counts as read.
        let words: Vec<&str> = command.split(|c: char| jstext::is_space(c) || "'\"`;|&()<>".contains(c)).filter(|w| !w.is_empty()).collect();
        if !words.iter().any(|w| READ_CMD.is_match(w)) {
            return Vec::new();
        }
        return unique(words.iter().filter(|w| TASK_OUTPUT.is_match(w)).map(|w| norm(call, w)));
    }
    let reads = parts.parts.iter().flat_map(|segment| {
        let words: Vec<&str> = segment.text.split(jstext::is_space).filter(|w| !w.is_empty()).collect();
        let reading = words.first().is_some_and(|w| READ_CMD.is_match(w));
        let named = words.into_iter().skip(1).filter(move |w| reading && !w.starts_with('-') && TASK_OUTPUT.is_match(unquote(w)));
        named.map(|w| norm(call, w)).collect::<Vec<_>>()
    });
    unique(reads)
}

fn is_sleep_loop(shell: &str, main_thread: bool) -> bool {
    if !shell.to_ascii_lowercase().contains("sleep") {
        return false;
    }
    let command = without_data_segment_arguments(shell);
    if !SLEEP_CMD.is_match(&command) {
        return false;
    }
    let rest = SLEEP_WITH_TIME.replace_all(&command, " ");
    // The main thread resumes a finished agent from the broker's finish log, so a loop on that log alone polls no build.
    let checked = if main_thread { FINISH_LOG.replace_all(&rest, " ") } else { rest.clone() };
    BUILD_FILE.is_match(&checked) && CHECK_CMD.is_match(&checked)
}

fn trunc(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > SHOWN_UNITS { format!("{}...", String::from_utf16_lossy(&units[..SHOWN_UNITS - 3])) } else { text.to_string() }
}

fn message(offence: i64, what: &str) -> String {
    let head = if offence >= BLOCK_AT {
        format!("BLOCKED (offence {offence}): polling a build instead of waiting once.")
    } else {
        format!("WARNING (offence {offence} of {} allowed): polling a build.", BLOCK_AT - 1)
    };
    let (harness, wait) = (HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S);
    format!(
        "
{head}
  {what}

Every tool call re-sends the whole transcript; waiting by polling costs hundreds of thousands of tokens (KIT-T355).
Rule (docs/wait-rule.md):
  - Run a long build/test in ONE foreground Bash call within the broker-wait-gate timeout ceiling (KIT-D104).
    The harness moves any foreground call to the background at {harness} s whatever its timeout. A subagent never backgrounds a
    build to wait on it; one that cannot finish in about {wait} s is scoped down, else a Handoff block in the ticket Notes
    names the exact command and the agent ends (the orchestrator runs it and resumes it).
  - A probe capture or census that outlasts one foreground call: `builds --run \"<command>\" --out <file>` runs it once in a
    process that outlives your turn, waits once in the same call, and names its end in target/broker/finished.log (KIT-T1283).
  - The end of a broker run or agent is one line in target/broker/finished.log. The main thread waits for it with ONE Monitor:
    `tail -F target/broker/finished.log | grep --line-buffered <run or agent id>`; a subagent never waits on it (Handoff, end).
  - A call the harness already moved to the background: Read its output file at most once, never sleep, poll or wait on
    it; a subagent writes the Handoff block and ends, the main thread reads the one finish notice.
  - Pipe the output through a filter keeping only failures, panics, assertion lines and the `test result` totals.
  - Never poll an output file, never sleep-loop, never re-run a whole suite to see one test: run that test by name.
"
    )
}

fn slot_of(call: &Call, agent: &str) -> String {
    let session = call.payload.session_id();
    let owner = [agent, session, "nosession"].into_iter().find(|s| !s.is_empty()).unwrap_or("nosession");
    let safe: String = owner.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_string() } else { "_".repeat(c.len_utf16()) }).collect();
    format!("waitpoll-{safe}")
}

impl Check for WaitPoll {
    fn name(&self) -> &'static str {
        "wait-poll"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        // It counts calls and finds `builds` behind any word, so the first reading has judged and counted this one.
        if call.payload.is_second_reading() {
            return Ok(Answer::pass());
        }
        let command = call.payload.command();
        let agent = call.agent();
        let files = output_reads(call);
        let looping = !command.is_empty() && is_sleep_loop(command, agent.is_empty());
        let open_run = if agent.is_empty() { None } else { run_asks::open_run(call) };
        if (files.is_empty() && !looping && open_run.is_none()) || !call.adopted() {
            return Ok(Answer::pass());
        }
        let marks = marker_excluded_lines(command, CHECK_ID);
        if marks.whole_file || !marks.lines.is_empty() {
            return Ok(Answer::pass());
        }
        let (turns, root, slot) = (tree_changes::turns_of(call), call.root(), slot_of(call, &agent));
        let mut state = turns.read(&root, &slot).filter(Value::is_object).unwrap_or_else(|| json!({ "reads": {}, "offences": 0 }));
        let mut events = Vec::new();
        for file in files {
            // A finished task's output cannot change: reading it again is not polling.
            if call.excluded(CHECK_ID, &file) || exited(&file).unwrap_or(false) {
                continue;
            }
            let count = state["reads"][&file].as_i64().unwrap_or(0) + 1;
            state["reads"][&file] = count.into();
            if count > FREE_READS {
                events.push(format!("read #{count} of {file}"));
            }
        }
        if looping && !call.excluded(CHECK_ID, &call.cwd) {
            events.push(format!("sleep/check loop: {}", trunc(command)));
        }
        let mut answer = Answer::pass();
        if let Some(run) = open_run.filter(|_| !call.excluded(CHECK_ID, &call.cwd)) {
            answer.refusal = run_asks::ask(&mut state, &run);
        }
        for what in events {
            let offences = state["offences"].as_i64().unwrap_or(0) + 1;
            state["offences"] = offences.into();
            let text = message(offences, &what);
            if offences >= BLOCK_AT {
                answer.refusal = Some(text + &exclude_footer(CHECK_ID, &call.transcript()));
                break;
            }
            answer = answer.warn(&text);
        }
        turns.write(&root, &state, &slot);
        Ok(answer)
    }
}
