//! What several checks of one call read, each worked out on the first ask; and what the call has to say.

use std::cell::OnceCell;
use std::fmt;

use hook_core::{Answer, Call};
use hook_dispatch_rules::live_roster::live_roster_rows;
use hook_dispatch_rules::Dispatch;
use kit_base::jstext;
use kit_store::cache::{say_once, Unavailable};
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::dispatch_readonly::{read_only_dispatch, read_only_row};
use kit_store::questions::dispatch_target::{is_worktree_isolation, row_shares_tree};
use kit_store::tickets::agent_roster::Row;
use kit_store::tickets::gate_tokens::MAINTAINER_PARALLEL;
use serde_json::Value;

pub(crate) struct Facts<'a> {
    pub call: &'a Call,
    pub root: &'a str,
    pub input: &'a Value,
    /// The payload has a `tool_input`; without one most checks judge nothing.
    pub has_input: bool,
    pub prompt: &'a str,
    pub dispatch: Dispatch<'a>,
    /// `subagent_type || agent_type || task_name`, trimmed, `(default)` when empty.
    pub label: String,
    read_only: OnceCell<bool>,
    target: OnceCell<String>,
    live: OnceCell<Vec<Row>>,
}

impl<'a> Facts<'a> {
    pub fn new(call: &'a Call, root: &'a str, input: &'a Value, has_input: bool, prompt: &'a str) -> Facts<'a> {
        let named = ["subagent_type", "agent_type", "task_name"]
            .iter()
            .filter_map(|key| input.get(*key).and_then(Value::as_str))
            .find(|name| !name.is_empty())
            .map_or("", jstext::trim);
        let label = if named.is_empty() { "(default)".to_string() } else { named.to_string() };
        let dispatch = Dispatch { root, input, prompt, env: &call.env, kit_root: &call.kit_root };
        Facts { call, root, input, has_input, prompt, dispatch, label, read_only: OnceCell::new(), target: OnceCell::new(), live: OnceCell::new() }
    }

    pub fn excluded(&self, check: &str) -> bool {
        self.call.excluded(check, self.root)
    }

    pub fn footer(&self, check: &str) -> String {
        exclude_footer(check, &self.call.transcript())
    }

    pub fn read_only(&self) -> bool {
        *self.read_only.get_or_init(|| read_only_dispatch(&self.dispatch.definitions(), self.root, &self.label, self.prompt))
    }

    /// The checkout the agent works in.
    pub fn target(&self) -> &str {
        self.target.get_or_init(|| self.dispatch.target_root())
    }

    pub fn isolated(&self) -> bool {
        is_worktree_isolation(self.input.get("isolation").and_then(Value::as_str).unwrap_or(""))
    }

    pub fn parallel_asked(&self) -> bool {
        MAINTAINER_PARALLEL.is_in(self.prompt)
    }

    /// An agent that writes in the checkout itself.
    pub fn writer(&self) -> bool {
        !self.isolated() && !self.read_only()
    }

    /// The live roster rows of the target checkout.
    pub fn live(&self) -> Vec<Row> {
        let all = self.live.get_or_init(|| live_roster_rows(self.root, self.call.clock, &self.call.env, &self.call.kit_root));
        all.iter().filter(|row| row_shares_tree(Some(&Value::Object((*row).clone())), self.target())).cloned().collect()
    }

    /// The live rows of agents that write.
    pub fn live_writers(&self) -> Vec<Row> {
        let definitions = self.dispatch.definitions();
        self.live().into_iter().filter(|row| !read_only_row(&definitions, self.root, &Value::Object(row.clone()))).collect()
    }
}

/// What the call has to say beside its refusals, in the order the JavaScript prints it.
#[derive(Default)]
pub(crate) struct Report {
    notes: String,
    warnings: String,
    context: Vec<String>,
    faults: Vec<(&'static str, String)>,
    unavailable: Option<Unavailable>,
}

impl Report {
    /// A line the agent reads, refused or not.
    pub fn warn(&mut self, line: &str) {
        self.warnings.push_str(line);
        self.warnings.push('\n');
    }

    /// A line of standard error, read with a refusal alone.
    pub fn note(&mut self, line: &str) {
        self.notes.push_str(line);
        self.notes.push('\n');
    }

    pub fn context(&mut self, text: String) {
        self.context.push(text);
    }

    pub fn fault(&mut self, check: &'static str, error: impl fmt::Display) {
        self.faults.push((check, error.to_string()));
    }

    /// The value of a check that may fail; a failure passes the check and is told.
    pub fn read<T: Default>(&mut self, check: &'static str, result: Result<T, impl fmt::Display>) -> T {
        result.unwrap_or_else(|error| {
            self.fault(check, error);
            T::default()
        })
    }

    /// The same for a check that asks the work-item database.
    pub fn asked<T: Default>(&mut self, result: Result<T, Unavailable>) -> T {
        result.unwrap_or_else(|why| {
            self.unavailable = Some(why);
            T::default()
        })
    }

    pub fn answer(self, refusal: Option<String>) -> Answer {
        let mut answer = match refusal {
            Some(text) => Answer::refuse(text),
            None => Answer::pass(),
        };
        answer.notes = self.notes;
        answer.warnings = self.warnings;
        for text in self.context {
            answer = answer.context(text);
        }
        for (check, error) in self.faults {
            answer = answer.fault(check, error);
        }
        answer
    }

    /// Says once a session that the database did not answer, where the agent reads it.
    pub fn say_unavailable(&mut self, facts: &Facts, refused: bool) {
        let Some(why) = self.unavailable.take() else { return };
        let Some(text) = say_once(&facts.call.env, facts.call.payload.session_id(), &why) else { return };
        if refused {
            self.notes.push_str(&text);
        } else {
            self.context(text);
        }
    }
}
