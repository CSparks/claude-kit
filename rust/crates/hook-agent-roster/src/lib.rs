//! PostToolUse on a delegation and on TaskStop, and SubagentStop (hooks/agent-roster.mjs): every delegation is kept in
//! the project's `.ai/agents.jsonl`, so clearing a session never loses one. The roster file is the whole record: the
//! check keeps nothing in memory, rows are only appended, and the rows of one id read as one agent, so a restarted
//! service or an event delivered again neither loses nor doubles an agent. It matters to Task, Agent and TaskStop.
//!
//! What it writes on standard error after PostToolUse or SubagentStop reaches no agent.

pub mod file_holders;
pub mod left_shells;
pub mod outcome;

use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_dispatch_rules::dispatch_worker::worker_paths;
use hook_dispatch_rules::live_roster::read_reconciled;
use hook_session_rules::blocks_hit::waiting_turn;
use hook_session_rules::reap_notes;
use kit_base::ids::ID_CITE_SRC;
use kit_base::jstext;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::agent_size::{keep_notice, RunCost};
use kit_store::block_triage::triage_footer;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::difficulty::parse_difficulty;
use kit_store::dispatch::agent_context::waste_flag;
use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::dispatch::dispatch_job::{dispatch_job, model_override};
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::frameworks::dispatch_readonly::declared_read_only;
use kit_store::questions::agent_format::agent_ref;
use kit_store::questions::dispatch_target::dispatch_target_root;
use kit_store::questions::orphan_shells::{orphan_lines, subagent_orphans};
use kit_store::tickets::agent_roster::{append_row, ending_row, updated_row, Row};
use kit_store::tickets::dispatch_ladder::Ladder;
use kit_store::tickets::model_tag::{is_known_model, strip_model_tag, Definitions};
use regex::Regex;
use serde_json::{json, Value};

pub const CHECK: &dyn Check = &AgentRoster;

const TASK_LABEL_MAX: usize = 140;
const COMMAND_MAX: usize = 120;
static ID_CITE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(ID_CITE_SRC).ok());

pub struct AgentRoster;

impl Check for AgentRoster {
    fn name(&self) -> &'static str {
        "agent-roster"
    }

    fn check_id(&self) -> &'static str {
        "roster"
    }

    /// A stop's row, holds and notes reach no agent, and reading the transcript for them is what takes long.
    fn after_answer(&self, event: Event) -> bool {
        event == Event::SubagentStop
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let ladder = read_ladder(&definitions(call)).ok();
        let roster = Roster { call, root: &root, ladder: ladder.as_ref() };
        Ok(if call.event() == Event::SubagentStop {
            roster.record_stop()
        } else if call.payload.tool_name() == "TaskStop" {
            roster.record_kill()
        } else {
            roster.record_dispatch()
        })
    }
}

fn definitions(call: &Call) -> Definitions<'_> {
    Definitions { env: &call.env, kit_root: &call.kit_root }
}

/// The first of the fields that holds a string with something in it, trimmed; "" when none does.
fn first_string<'a>(fields: &[(&'a Value, &str)]) -> &'a str {
    fields.iter().filter_map(|(from, key)| from.get(*key)?.as_str()).map(jstext::trim).find(|text| !text.is_empty()).unwrap_or("")
}

fn clip(text: &str, max: usize) -> String {
    let one = jstext::trim(&text.split(jstext::is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")).to_string();
    let units: Vec<u16> = one.encode_utf16().collect();
    if units.len() <= max {
        one
    } else {
        format!("{}…", String::from_utf16_lossy(&units[..max - 1]))
    }
}

fn base36(mut n: u64) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            return digits.iter().rev().collect();
        }
    }
}

fn record(entries: Vec<(&str, Value)>) -> Row {
    entries.into_iter().map(|(key, value)| (key.to_string(), value)).collect()
}

/// What a thread of a scope returned; its panic goes on in this one.
fn joined<T>(running: std::thread::ScopedJoinHandle<'_, T>) -> T {
    running.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// An agent list that could not be written is a fault: the agent would be missing from it, or never closed, unseen.
fn unlisted(answer: Answer, written: Result<(), String>) -> Answer {
    match written {
        Ok(()) => answer,
        Err(why) => answer.fault("roster-row", why),
    }
}

struct Roster<'a> {
    call: &'a Call,
    root: &'a str,
    ladder: Option<&'a Ladder>,
}

impl Roster<'_> {
    fn holders(&self) -> Holders {
        Holders { dir: holders_dir(&self.call.env) }
    }

    fn update(&self, id: &str, patch: Row) -> Result<(), String> {
        self.append(&updated_row(&Value::from(id), &patch))
    }

    fn append(&self, row: &Row) -> Result<(), String> {
        append_row(self.root, row, self.call.clock.now_ms, self.ladder, &self.call.env)
    }

    /// The row is written in flight whatever the agent did: a synchronous agent's stop row lands first, and a stopped
    /// row is never reopened.
    fn record_dispatch(&self) -> Answer {
        let call = self.call;
        let payload = call.payload.value();
        let Some(input) = payload.get("tool_input").filter(|input| input.is_object() || input.is_array()) else {
            return Answer::pass();
        };
        let none = Value::Null;
        let response = payload.get("tool_response").or_else(|| payload.get("tool_result")).unwrap_or(&none);
        let given = first_string(&[
            (response, "agent_id"),
            (response, "agentId"),
            (response, "task_id"),
            (response, "taskId"),
            (response, "id"),
            (input, "agent_id"),
            (input, "task_id"),
        ]);
        // A minted id comes from the tool call where there is one, so the same event seen twice names one agent.
        let id = match (given, call.payload.tool_use_id()) {
            ("", "") => format!("agent-{}", base36(call.clock.now_ms.max(0) as u64)),
            ("", tool_use) => format!("agent-{tool_use}"),
            (given, _) => given.to_string(),
        };
        let label = strip_model_tag(first_string(&[(input, "description"), (input, "task"), (input, "title"), (input, "prompt"), (input, "message")]), self.ladder);
        let task = clip(if label.is_empty() { "(no description)" } else { label }, TASK_LABEL_MAX);
        let scope = Some(first_string(&[(input, "subagent_type"), (input, "agent_type"), (input, "subagentType"), (input, "task_name"), (input, "type")]))
            .filter(|s| !s.is_empty())
            .unwrap_or("general");
        let background = ["run_in_background", "runInBackground", "background"]
            .iter()
            .any(|key| input.get(*key) == Some(&Value::Bool(true)) || input.get(*key).and_then(Value::as_str) == Some("true"));
        let target = dispatch_target_root(self.root, input, &call.env);
        let model = definitions(call).row_model(self.root, input, payload);
        if model.is_empty() || !is_known_model(&model, self.ladder) {
            let cause = if model.is_empty() { "no resolvable model".to_string() } else { format!("unknown model \"{model}\"") };
            return Answer::refuse(format!(
                "BLOCKED: agent roster refused an unlabelled row for {id} ({scope}): {cause} (KIT-T403). Re-dispatch with an explicit model:'sonnet'|'opus'|'haiku'.\n{}",
                triage_footer(&call.transcript())
            ));
        }
        let prompt = first_string(&[(input, "prompt"), (input, "message")]);
        let mut row = record(vec![
            ("id", id.clone().into()),
            ("status", "in-flight".into()),
            ("task", task.into()),
            ("scope", scope.into()),
            ("background", background.into()),
            ("isolation", first_string(&[(input, "isolation")]).into()),
            ("targetRoot", target.clone().into()),
            ("model", model.into()),
        ]);
        let job = dispatch_job(&definitions(call), self.root, input);
        if !job.is_empty() {
            row.insert("job".into(), job.into());
        }
        let overridden = model_override(prompt);
        if !overridden.is_empty() {
            row.insert("modelOverride".into(), overridden.into());
        }
        let assessed = parse_difficulty(prompt).or_else(|| parse_difficulty(input.get("description").and_then(Value::as_str).unwrap_or("")));
        if let Some(assessed) = assessed.filter(|a| a.problems.is_empty()) {
            row.insert("difficulty".into(), json!({ "tier": assessed.tier, "sum": assessed.sum, "family": assessed.family }));
        }
        let session = call.payload.session_id();
        if !background && !session.is_empty() {
            self.holders().release_tree(&target, session);
        }
        row.extend(outcome::from_response(response));
        let read_only = declared_read_only(prompt);
        if !read_only.is_empty() {
            row.insert("readOnly".into(), read_only.into());
        }
        if let Some(paths) = worker_paths(prompt, &target) {
            row.insert("paths".into(), paths.into());
        }
        let tickets = tickets_cited(prompt);
        if !tickets.is_empty() {
            row.insert("tickets".into(), tickets.into());
        }
        let file = first_string(&[(response, "output_file"), (response, "outputFile"), (response, "output_path"), (response, "outputPath"), (response, "transcript_path")]);
        if !file.is_empty() {
            row.insert("outputFile".into(), file.into());
        }
        row.insert("source".into(), "posttooluse".into());
        let answer = unlisted(Answer::pass(), self.append(&row));
        let brief = first_string(&[(input, "description"), (input, "task"), (input, "title"), (input, "prompt"), (input, "message")]);
        if !brief.is_empty() && !ID_CITE.as_ref().is_some_and(|cite| cite.is_match(brief)) {
            return answer.note("delegation cites no ticket — ground it in one if this is real work\n");
        }
        answer
    }

    /// The terminal row of a finished agent, with its outcome; never its result text.
    fn record_stop(&self) -> Answer {
        let call = self.call;
        let payload = call.payload.value();
        let id = first_string(&[(payload, "agent_id"), (payload, "agentId"), (payload, "task_id"), (payload, "id")]);
        if id.is_empty() {
            return Answer::pass();
        }
        let scope = first_string(&[(payload, "agent_type"), (payload, "agentType")]);
        let transcript = first_string(&[(payload, "agent_transcript_path"), (payload, "agentTranscriptPath")]);
        // Releasing the holds lists hundreds of folders and nothing of the answer depends on it, so it runs beside all
        // the rest of the stop.
        let holders = self.holders();
        std::thread::scope(|running| {
            running.spawn(|| call.env.timed("stop.release", || holders.release_agent(id)));
            self.close_row(id, scope, transcript)
        })
    }

    /// The finished agent's row, the notices its transcript calls for, and the record of its outcome.
    fn close_row(&self, id: &str, scope: &str, transcript: &str) -> Answer {
        let call = self.call;
        let payload = call.payload.value();
        let (root, clock, env, kit_root) = (self.root, call.clock, &call.env, &call.kit_root);
        let (outcome, rows) = std::thread::scope(|running| {
            let rows = running.spawn(|| env.timed("stop.agents", || read_reconciled(root, clock, env, kit_root)));
            let outcome = env.timed("stop.transcript", || outcome::from_transcript(transcript, env));
            (outcome, joined(rows))
        });
        let roster = rows.into_iter().find(|r| r.get("id").and_then(Value::as_str) == Some(id)).unwrap_or_default();
        let mut answer = Answer::pass();
        let mut seen = roster.clone();
        seen.insert("id".into(), id.into());
        seen.extend(outcome.clone());
        let model = [roster.get("model"), outcome.get("resolvedModel")].into_iter().flatten().find(|m| m.as_str().is_some_and(|s| !s.is_empty())).cloned();
        let mut patch = record(vec![("status", "done".into())]);
        if !scope.is_empty() {
            patch.insert("scope".into(), scope.into());
        }
        if let Some(model) = model {
            patch.insert("model".into(), model);
        }
        patch.extend(outcome.clone());
        patch.insert("source".into(), "subagentstop".into());
        let mut flagged = seen.clone();
        flagged.insert("transcript".into(), transcript.into());
        let flag = std::thread::scope(|running| {
            let waste = || waste_flag(&flagged, env, &|lines: &[&str]| collapse_repeats(lines, MIN_RUN));
            let flag = running.spawn(move || env.timed("stop.waste", waste));
            answer = env.timed("stop.shells", || self.report_orphans(std::mem::replace(&mut answer, Answer::pass()), id, &seen, transcript));
            let written = env.timed("stop.row", || self.update(id, patch));
            answer = unlisted(std::mem::replace(&mut answer, Answer::pass()), written);
            joined(flag)
        });
        if !flag.is_empty() {
            answer = answer.note(&format!("RETIRE {}:{flag}\n", agent_ref(&seen, self.ladder)));
        }
        // The whole transcript is streamed, whatever its size, once the agent's row says it ended.
        let cost = env.timed("stop.cost", || RunCost::of(transcript));
        env.timed("stop.outcome", || outcome::append(self.root, id, &roster, payload, &outcome, cost, clock.now_ms));
        self.tell_cost(id, &seen, transcript, cost);
        answer
    }

    /// A finished run that was wasteful is kept as one line for the coordinator, which `agent-size-notice` hands over.
    fn tell_cost(&self, id: &str, row: &Row, transcript: &str, cost: Option<RunCost>) {
        let call = self.call;
        let large = self.ladder.and_then(|ladder| ladder.agent_size.no_new_work);
        let (Some(cost), Some(large), session) = (cost, large, call.payload.session_id()) else { return };
        if session.is_empty() || !cost.wasteful(large) || waiting_turn(transcript, &call.env) {
            return;
        }
        keep_notice(&call.env, session, id, &cost.line(&agent_ref(row, self.ladder)));
    }

    /// The stopped agent's background shells that never exited: listed, kept on its row, and named at the next session
    /// start where they still run. None is ended. A stop that only waits for the agent's own running shell is no end.
    fn report_orphans(&self, mut answer: Answer, id: &str, row: &Row, transcript: &str) -> Answer {
        let call = self.call;
        if waiting_turn(transcript, &call.env) {
            return answer;
        }
        let orphans = subagent_orphans(call.payload.value(), self.root, call.clock.now_ms, &call.env);
        if orphans.is_empty() {
            return answer;
        }
        answer = answer.note(&format!(
            "AGENT {} ENDED WITH {} LIVE BACKGROUND TASK(S) (KIT-D115): an agent writes its handoff and ends with nothing running.\n{}\n",
            agent_ref(row, self.ladder),
            orphans.len(),
            orphan_lines(&orphans).join("\n")
        ));
        let ids: Vec<&str> = orphans.iter().map(|o| o.id.as_str()).collect();
        answer = unlisted(answer, self.update(id, record(vec![("orphan_shells", json!(ids))])));
        let task = row.get("task").and_then(Value::as_str).map_or(String::new(), |task| format!(" ({task})"));
        let clip_command = |command: &str| clip(command, COMMAND_MAX);
        let lines = left_shells::left_running(&orphans, &format!("{id}{task}"), &clip_command, self.root, &call.env);
        if let Err(error) = reap_notes::keep(&lines, &call.env) {
            answer = answer.fault("reap-notes", error);
        }
        answer
    }

    /// A TaskStop kills a task and no SubagentStop follows: its holds go and its row closes here.
    fn record_kill(&self) -> Answer {
        let none = Value::Null;
        let payload = self.call.payload.value();
        let input = payload.get("tool_input").unwrap_or(&none);
        let response = payload.get("tool_response").unwrap_or(&none);
        let id = first_string(&[(input, "task_id"), (input, "shell_id"), (response, "task_id")]);
        if id.is_empty() {
            return Answer::pass();
        }
        self.holders().release_agent(id);
        let patch = record(vec![("status", "killed".into()), ("reason", "taskstop".into()), ("source", "taskstop".into())]);
        let row = ending_row(self.root, &Value::from(id), &patch);
        unlisted(Answer::pass(), row.map_or(Ok(()), |row| self.append(&row)))
    }
}
