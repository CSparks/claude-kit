//! A hook check that throws is skipped, never silently (hooks/lib/check-fault.mjs). One `Faults` lives for one hook
//! call: the checks report into it, and `announce` says what the call then writes. Filing stays in
//! `hooks/lib/check-fault-file.mjs`.

use std::fs;
use std::io::Write;
use std::sync::{Mutex, PoisonError};

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::runner::{run_program, Program};
use kit_base::Env;
use serde_json::{Map, Value};

mod test_store;
mod unfiled;

pub use test_store::is_storeless_test;

/// The hook events whose `additionalContext` reaches the agent.
pub const CONTEXT_EVENTS: &[&str] =
    &["PreToolUse", "PostToolUse", "PostToolUseFailure", "UserPromptSubmit", "SessionStart", "SubagentStart"];

const FILE_LIMIT_MS: u64 = 5000;
const BLOCK_STATUS: i32 = 2;
const STACK_LINES: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub gate: String,
    pub check: String,
    pub name: String,
    pub message: String,
    pub stack: String,
}

impl Fault {
    fn first_line(&self) -> &str {
        self.message.split('\n').next().unwrap_or("")
    }

    fn name(&self) -> &str {
        if self.name.is_empty() { "Error" } else { &self.name }
    }

    /// The `fileKitBug` argument for this fault, in a session working in `cwd`.
    pub fn ticket(&self, cwd: &str) -> Value {
        let full = if self.stack.is_empty() { &self.message } else { &self.stack };
        let detail: Vec<&str> = full.split('\n').take(STACK_LINES).collect();
        let mut ticket = Map::new();
        ticket.insert("shape".into(), Value::from(format!("gate-check-error:{}:{}", self.gate, self.check)));
        ticket.insert("title".into(), Value::from(format!("{} check {} threw and was skipped: {}", self.gate, self.check, self.first_line())));
        ticket.insert("detail".into(), Value::from(detail.join("\n")));
        ticket.insert("project".into(), Value::from(jspath::basename(Style::native(), cwd)));
        Value::Object(ticket)
    }

    /// What the agent is told; `id` is the filed ticket, "" when none.
    pub fn described(&self, id: &str) -> String {
        let filed = if id.is_empty() {
            "Nothing could be filed: report it to the coordinator.".to_string()
        } else {
            format!("Filed in the kit store as {id}; report it to the coordinator.")
        };
        format!(
            "KIT FAULT ({}): the {} check threw and was SKIPPED, so this call was not judged by it: {}: {}. {filed}",
            self.gate,
            self.check,
            self.name(),
            self.first_line()
        )
    }
}

/// How the hook call ended, as `announce` needs it.
#[derive(Clone, Copy, Debug)]
pub struct Ending<'a> {
    pub code: i32,
    pub event: &'a str,
    pub session: &'a str,
    /// Standard output was written before the first fault.
    pub written_before: bool,
    /// Standard output produced after the first fault, not yet written.
    pub held: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Announcement {
    /// Replaces the held output.
    pub stdout: String,
    pub stderr: String,
}

/// The hook's own output with the fault text added: one JSON object stays one object.
pub fn with_context(output: &str, event: &str, text: &str) -> String {
    let hook_output = |context: String| {
        let mut own = Map::new();
        own.insert("hookEventName".into(), Value::from(event));
        own.insert("additionalContext".into(), Value::from(context));
        Value::Object(own)
    };
    if jstext::trim(output).is_empty() {
        let mut value = Map::new();
        value.insert("hookSpecificOutput".into(), hook_output(text.to_string()));
        return jstext::to_json(&Value::Object(value));
    }
    let appended = || format!("{}{}{text}\n", output, if output.ends_with('\n') { "" } else { "\n" });
    match serde_json::from_str::<Value>(output) {
        Ok(Value::Object(mut value)) => {
            let own = match value.get("hookSpecificOutput") {
                Some(Value::Object(own)) => Some(own.clone()),
                None | Some(Value::Null | Value::Bool(false)) => None,
                // A truthy non-object is spread into the new object by the JavaScript.
                Some(_) => Some(Map::new()),
            };
            let mut own = own.unwrap_or_else(|| {
                let mut fresh = Map::new();
                fresh.insert("hookEventName".into(), Value::from(event));
                fresh
            });
            let earlier = own.get("additionalContext").and_then(Value::as_str).unwrap_or("");
            let context = if earlier.is_empty() { text.to_string() } else { format!("{earlier}\n{text}") };
            own.insert("additionalContext".into(), Value::from(context));
            value.insert("hookSpecificOutput".into(), Value::Object(own));
            jstext::to_json(&Value::Object(value))
        }
        Ok(value @ Value::Array(_)) => jstext::to_json(&value),
        _ => appended(),
    }
}

fn kit_home(env: &Env) -> String {
    env.non_empty("CLAUDE_HOME").map_or_else(|| jspath::join(Style::native(), &[&env.home_dir(), ".claude"]), str::to_string)
}

fn pending_dir(env: &Env) -> String {
    jspath::join(Style::native(), &[&kit_home(env), "claude-kit-check-faults"])
}

/// `name` as a file name: letters, digits, `_` and `-` stand, every other UTF-16 unit is `_`.
fn safe_name(name: &str) -> String {
    name.chars()
        .flat_map(|c| {
            let kept = c.is_ascii_alphanumeric() || c == '_' || c == '-';
            std::iter::repeat_n(if kept { c } else { '_' }, if kept { 1 } else { c.len_utf16() })
        })
        .collect()
}

fn pending_file(env: &Env, session: &str) -> String {
    jspath::join(Style::native(), &[&pending_dir(env), &format!("{}.jsonl", safe_name(session))])
}

/// Keeps a notice for the session's next prompt; false when it could not be kept.
fn hold(env: &Env, session: &str, text: &str) -> bool {
    let row = format!("{}\n", jstext::to_json(&Value::from(text)));
    fs::create_dir_all(pending_dir(env)).is_ok()
        && fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(pending_file(env, session))
            .and_then(|mut file| file.write_all(row.as_bytes()))
            .is_ok()
}

/// The notices held for this session, removed; each once.
pub fn take_pending_faults(env: &Env, session: &str) -> Vec<String> {
    if session.is_empty() {
        return Vec::new();
    }
    let file = pending_file(env, session);
    let Ok(bytes) = fs::read(&file) else { return Vec::new() };
    let mut rows: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&bytes).split('\n').filter(|line| !line.is_empty()) {
        let Ok(value) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let row = value.as_str().map_or_else(|| jstext::to_json(&value), str::to_string);
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    let _ = fs::remove_file(file);
    rows
}

/// Runs the JavaScript filer once for all tickets: one id per ticket, "" where none was filed. One filer runs at a time,
/// and the callers after it wait for their turn. A ticket that got no id goes with a later filing.
pub fn file_tickets(env: &Env, kit_root: &str, cwd: &str, tickets: &[Value]) -> Vec<String> {
    if test_store::refused(env) {
        return vec![String::new(); tickets.len()];
    }
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let filer = jspath::join(Style::native(), &[kit_root, "hooks", "lib", "check-fault-file.mjs"]);
    let own: Vec<unfiled::Claim> = tickets.iter().map(|ticket| unfiled::keep(env, ticket)).collect();
    let earlier = unfiled::earlier(env, &own);
    let claims: Vec<&unfiled::Claim> = own.iter().chain(&earlier).collect();
    let input = jstext::to_json(&Value::Array(claims.iter().map(|claim| claim.ticket.clone()).collect()));
    let ran = run_program(&Program {
        program: "node",
        args: &[&filer],
        cwd,
        env,
        stdin: Some(input.as_bytes()),
        limit_ms: Some(FILE_LIMIT_MS),
    });
    // A line with its newline is a ticket the filer came through, also when it was stopped later.
    let out = String::from_utf8_lossy(&ran.stdout);
    let mut ids: Vec<String> = out.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n')).map(|line| line.trim_end_matches('\r').to_string()).collect();
    unfiled::settle(&claims, &ids);
    ids.resize(tickets.len(), String::new());
    ids
}

#[derive(Clone, Debug, Default)]
pub struct Faults {
    list: Vec<Fault>,
}

impl Faults {
    pub fn check_fault(&mut self, fault: Fault) {
        self.list.push(fault);
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn tickets(&self, cwd: &str) -> Vec<Value> {
        self.list.iter().map(|fault| fault.ticket(cwd)).collect()
    }

    /// What the call writes once it has ended; `ids` answer `tickets`. Keeps the notice where the event has no channel.
    pub fn announce(&mut self, env: &Env, ids: &[String], ending: Ending) -> Announcement {
        if self.list.is_empty() {
            return Announcement { stdout: ending.held.to_string(), stderr: String::new() };
        }
        let text: Vec<String> =
            self.list.iter().enumerate().map(|(i, fault)| fault.described(ids.get(i).map_or("", String::as_str))).collect();
        let text = text.join("\n");
        let mut stderr = format!("{text}\n");
        let event = if ending.event.is_empty() { "PreToolUse" } else { ending.event };
        let open = ending.code == 0 && CONTEXT_EVENTS.contains(&event) && !ending.written_before;
        let stdout = if open { with_context(ending.held, event, &text) } else { ending.held.to_string() };
        if !open && ending.code != BLOCK_STATUS && !ending.session.is_empty() && !hold(env, ending.session, &text) {
            stderr.push_str("check-fault: the notice for the next prompt could not be kept\n");
        }
        self.list.clear();
        Announcement { stdout, stderr }
    }
}
