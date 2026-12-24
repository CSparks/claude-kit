//! The working-tree questions of one call, asked of the libraries with this call's repo, shell and environment.

use hook_core::Call;
use kit_broker::build_output::{BuildOutputJudge, JudgeOptions};
use kit_shell::judges::identical_renames::unmoved_hand_writes;
use kit_shell::judges::inert_command::{is_inert_command, InertCall};
use kit_shell::judges::shell_snapshot::{hand_written_sources, head_of, snapshot_dirty, HandWritten};
use kit_shell::shell_segments::shell_of_tool;
use kit_store::ignore_state::{ignore_snapshot, Snapshot};
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

pub struct Tree<'a> {
    pub call: &'a Call,
    pub turns: &'a TurnStore,
    pub root: &'a str,
}

impl Tree<'_> {
    pub fn inert_call(&self) -> InertCall<'_> {
        InertCall {
            root: self.root,
            shell: shell_of_tool(self.call.payload.tool_name()),
            hook_cwd: &self.call.cwd,
            kit_root: &self.call.kit_root,
            env: &self.call.env,
            turns: self.turns,
        }
    }

    /// True when the command can write no source file.
    pub fn is_inert(&self, command: &str) -> bool {
        is_inert_command(command, &self.inert_call())
    }

    /// The `files`, `ignore` and `head` of a snapshot, in the order the JavaScript keeps them.
    pub fn snapshot(&self) -> Result<Map<String, Value>, String> {
        let env = &self.call.env;
        let files = snapshot_dirty(self.root, env)?;
        let ignore = serde_json::to_value(ignore_snapshot(self.root, env)).map_err(|error| error.to_string())?;
        Ok(Map::from_iter([
            ("files".to_string(), Value::Object(files)),
            ("ignore".to_string(), ignore),
            ("head".to_string(), Value::from(head_of(self.root, env))),
        ]))
    }

    /// The source files `command` created or changed since the snapshot `before`, build output left out.
    pub fn hand_written(&self, before: &Value, files: &Map<String, Value>, command: &str, head: &str) -> Result<Vec<String>, String> {
        let ignore: Option<Snapshot> = before.get("ignore").and_then(|v| serde_json::from_value(v.clone()).ok());
        let output_of = |marker_stands: &dyn Fn(&str) -> bool, rel: &str| {
            let options = JudgeOptions { marker_stands, ignored_stands: false };
            BuildOutputJudge::new(self.root, options, &self.call.env).is_output(rel)
        };
        hand_written_sources(&HandWritten {
            call: self.inert_call(),
            before: files,
            command,
            head_before: head,
            ignore_before: ignore.as_ref(),
            can_write: false,
            after: None,
            captured: None,
            output_of: &output_of,
        })
    }

    /// `rels` without the byte-identical git renames.
    pub fn unmoved(&self, rels: &[String]) -> Vec<String> {
        unmoved_hand_writes(self.root, rels, &self.call.env)
    }
}
