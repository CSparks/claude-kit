//! An Edit or Write whose pre-write ran out of time landed unjudged; the commit judges the lines added to it since, by
//! running the pre-write check on them in this process (hooks/lib/unchecked-writes.mjs).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use hook_core::{Call, Payload};
use kit_base::exec::{git_try, GitOutcome};
use kit_base::jspath::{join, Style};
use kit_base::repo_fs::head_commit;
use kit_store::turn_state::TurnStore;
use regex::Regex;
use serde_json::{json, Value};

const SLOT: &str = "unchecked";
/// One deadline for all the judging of one commit, well inside the gate's own limit.
const JUDGE_TIME: Duration = Duration::from_secs(60);

static HUNK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^@@ -\S+ \+(\d+)(?:,(\d+))? @@").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));
static CHECK_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(id: ([a-z0-9-]+)\)").unwrap_or_else(|error| unreachable!("fixed pattern: {error}")));

/// What the gate says of the held files.
#[derive(Default)]
pub struct Held {
    /// The refusal of the commit's own files, empty when they pass.
    pub refusal: String,
    /// Files committed unchecked that this commit leaves out.
    pub warnings: Vec<String>,
}

struct Added {
    content: String,
    base_lines: usize,
    /// `None`: every line.
    lines: Option<Vec<u64>>,
}

struct Judge<'a> {
    call: &'a Call,
    turns: &'a TurnStore,
    root: &'a str,
    deadline: Instant,
}

fn text<'r>(record: &'r Value, key: &str) -> &'r str {
    record.get(key).and_then(Value::as_str).unwrap_or("")
}

fn time(record: &Value, key: &str) -> Option<i64> {
    record.get(key).and_then(Value::as_i64)
}

/// The newest record of each path no judgement has covered, in first-held order.
fn pending(records: Vec<Value>) -> Vec<(String, Value)> {
    let mut open: Vec<(String, Value)> = Vec::new();
    for mut record in records {
        let path = text(&record, "p").to_string();
        let at = open.iter().position(|(p, _)| *p == path);
        match (time(&record, "upTo"), at) {
            (None, at) => {
                if let Some(at) = at {
                    let before = &open[at].1;
                    let new = record["e"].as_bool().unwrap_or(false) && before["e"] != Value::Bool(false);
                    let head = before.get("h").cloned();
                    record["e"] = Value::Bool(new);
                    if let Some(head) = head {
                        record["h"] = head;
                    }
                    open[at].1 = record;
                } else {
                    open.push((path, record));
                }
            }
            (Some(up_to), Some(at)) if time(&open[at].1, "t").is_some_and(|t| t <= up_to) => {
                open.remove(at);
            }
            _ => {}
        }
    }
    open
}

impl Judge<'_> {
    fn on_disk(&self, rel: &str) -> Option<String> {
        std::fs::read(join(Style::native(), &[self.root, rel])).ok().map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
    }

    fn cover(&self, record: &Value) {
        self.turns.append_record(self.root, SLOT, &json!({ "p": record["p"], "upTo": record["t"] }));
    }

    /// The paths a commit made since their record changed: they went in unjudged. All of them where git cannot say.
    fn committed_since(&self, open: &[(String, Value)]) -> HashSet<String> {
        let head = head_commit(self.root);
        let mut changed: HashMap<&str, GitOutcome> = HashMap::new();
        let mut slipped = HashSet::new();
        for (rel, record) in open {
            let base = text(record, "h");
            if base.is_empty() || base == head {
                continue;
            }
            let listing = changed.entry(base).or_insert_with(|| {
                git_try(&["-c", "core.quotepath=off", "diff", "--name-only", "--no-renames", base, "HEAD"], self.root, &self.call.env)
            });
            if !listing.ok || listing.out.split('\n').any(|line| line == rel) {
                slipped.insert(rel.clone());
            }
        }
        slipped
    }

    /// What was added to `rel` since `from`; `Ok(None)` when the commit holds no such file.
    fn addition(&self, rel: &str, from_worktree: bool, from: &str) -> Result<Option<Added>, String> {
        let (root, env) = (self.root, &self.call.env);
        let from = if from.is_empty() { "HEAD" } else { from };
        let content = if from_worktree {
            let Some(content) = self.on_disk(rel) else { return Ok(None) };
            content
        } else {
            let staged = git_try(&["show", &format!(":{rel}")], root, env);
            if !staged.ok {
                let listed = git_try(&["--literal-pathspecs", "ls-files", "--", rel], root, env);
                let is_absent = listed.ok && listed.out.trim().is_empty();
                return if is_absent { Ok(None) } else { Err(staged.out.trim().to_string()) };
            }
            staged.out.replace("\r\n", "\n")
        };
        let base = git_try(&["show", &format!("{from}:{rel}")], root, env);
        if !base.ok {
            return Ok(Some(Added { content, base_lines: 0, lines: None }));
        }
        let mut args = vec!["diff", "--no-ext-diff", "-U0"];
        if !from_worktree {
            args.push("--cached");
        }
        args.extend([from, "--", rel]);
        let diff = git_try(&args, root, env);
        let lines = diff.ok.then(|| {
            HUNK.captures_iter(&diff.out)
                .flat_map(|hunk| {
                    let start: u64 = hunk[1].parse().unwrap_or(0);
                    let count: u64 = hunk.get(2).and_then(|c| c.as_str().parse().ok()).unwrap_or(1);
                    start..start + count
                })
                .collect()
        });
        Ok(Some(Added { content, base_lines: base.out.replace("\r\n", "\n").split('\n').count(), lines }))
    }

    /// The pre-write refusal of the added lines, `None` when they pass.
    fn refused(&self, rel: &str, record: &Value, added: &Added) -> Result<Option<String>, String> {
        let file = join(Style::native(), &[self.root, rel]);
        let payload = json!({
            "hook_event_name": "PreToolUse", "tool_name": "Write", "cwd": self.root, "agent_type": record["a"],
            "tool_input": { "file_path": file, "content": added.content },
            "replay": { "baseLines": added.base_lines, "lines": added.lines, "existed": record["e"] },
        });
        let call = Call {
            payload: Payload::from_value(payload).map_err(|error| error.to_string())?,
            env: self.call.env.clone(),
            clock: self.call.clock,
            cwd: self.root.to_string(),
            command_dir: String::new(),
            kit_root: self.call.kit_root.clone(),
            deadline: self.deadline,
        };
        match hook_pre_write::CHECK.run(&call) {
            Ok(answer) => Ok(answer.refusal),
            Err(error) => Err(error.to_string()),
        }
    }

    /// The lines of the refusal of one held file, the checks that failed, and the content when it passed.
    fn verdict(&self, rel: &str, record: &Value, from_worktree: bool) -> (Vec<String>, String, Option<String>) {
        let unread = |why: String| (vec![format!("  {rel}: the file could not be read to check it ({why}).")], String::new(), None);
        let added = match self.addition(rel, from_worktree, text(record, "h")) {
            Ok(Some(added)) => added,
            Ok(None) => return (Vec::new(), String::new(), None),
            Err(why) => return unread(why),
        };
        if added.lines.as_ref().is_some_and(Vec::is_empty) {
            return (Vec::new(), String::new(), Some(added.content));
        }
        if Instant::now() >= self.deadline {
            return (vec![format!("  {rel}: the check did not finish this time (out of time); commit again.")], String::new(), None);
        }
        match self.refused(rel, record, &added) {
            Ok(None) => (Vec::new(), String::new(), Some(added.content)),
            Ok(Some(said)) => {
                let mut ids: Vec<&str> = CHECK_ID.captures_iter(&said).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
                ids.dedup();
                let failed = if ids.is_empty() { said.trim().lines().next().unwrap_or("").to_string() } else { ids.join(", ") };
                (vec![format!("  {rel}"), said.trim_end().to_string()], failed, None)
            }
            Err(why) => (vec![format!("  {rel}: the check did not finish this time ({why}); commit again.")], String::new(), None),
        }
    }
}

pub fn held(call: &Call, turns: &TurnStore, root: &str, paths: &[String], from_worktree: &dyn Fn(&str) -> bool) -> Held {
    let open = pending(turns.read_records(root, SLOT));
    if open.is_empty() {
        return Held::default();
    }
    let judge = Judge { call, turns, root, deadline: Instant::now() + JUDGE_TIME };
    let slipped = judge.committed_since(&open);
    let exists = |rel: &str| Path::new(&join(Style::native(), &[root, rel])).exists();
    // A file deleted since has nothing left to judge, unless a commit still holds what went in unchecked.
    let is_in_head = |rel: &str| {
        let listed = git_try(&["ls-tree", "--name-only", "HEAD", "--", rel], root, &call.env);
        !listed.ok || !listed.out.trim().is_empty()
    };
    for (rel, record) in open.iter().filter(|(rel, _)| !paths.contains(rel) && !exists(rel)) {
        if !slipped.contains(rel) || !is_in_head(rel) {
            judge.cover(record);
        }
    }
    // The commit's own files are judged first: they alone can refuse it, and they alone end a record.
    let mut refused = Vec::new();
    for rel in paths {
        let Some((_, record)) = open.iter().find(|(p, _)| p == rel) else { continue };
        let (said, _, passed) = judge.verdict(rel, record, from_worktree(rel));
        if passed.is_some() && judge.on_disk(rel) == passed {
            judge.cover(record);
        }
        refused.extend(said);
    }
    let warnings = open
        .iter()
        .filter(|(rel, _)| !paths.contains(rel) && slipped.contains(rel) && exists(rel))
        .filter_map(|(rel, record)| {
            let failed = judge.verdict(rel, record, true).1;
            (!failed.is_empty()).then(|| {
                format!("WARN unchecked write: {rel} was committed unchecked and fails {failed}. Fix those lines with Edit and commit that file (KIT-T2254).")
            })
        })
        .collect();
    let refusal = if refused.is_empty() {
        String::new()
    } else {
        let mut lines = vec![
            String::new(),
            "BLOCKED: written while pre-write was ended at its time limit, so judged now and not passed (KIT-T2247).".to_string(),
            String::new(),
        ];
        lines.extend(refused);
        lines.extend(["".to_string(), "Fix each file with Edit or Write, then commit again.".to_string(), String::new()]);
        lines.join("\n")
    };
    Held { refusal, warnings }
}
