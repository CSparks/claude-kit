//! Every refusal with the check that gave it, and the verdicts on them (hooks/lib/gate-strictness.mjs), one JSON line each
//! in `<claude home>/claude-kit-state`; and the replacement of each habit the gates refuse most
//! (hooks/lib/refused-habits.mjs).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::LazyLock;

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::questions::reap_state;
use regex::Regex;
use serde_json::{Map, Value};

const FILE: &str = "gate-strictness.jsonl";
const MAX_LINES: usize = 5000;
const NOTE_MAX: usize = 200;

static CHECK_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(id: ([A-Za-z0-9_-]+)\)|check-id:? ([A-Za-z0-9_-]+)").expect("a fixed pattern"));

/// Check id and what to do instead.
pub const HABITS: [(&str, &str); 6] = [
    ("one-file-search", "one file or a line range: the Read tool, never cat/sed/head/tail/grep, saved logs too (search one: q code <text> --dir <file>); a file outside every repo passes when its path is written out"),
    ("store-grep", "A .ai/ item: q show <id> [<id> ...]"),
    ("source-discovery", "a folder or tree is q code <text> --path <dir>, never the Grep tool"),
    ("source-shell-write", "a new file you author, drafts included: the Write tool, never a heredoc or redirect (`target/` apart); edits: the Edit tool"),
    ("store-write", "changing a .ai item: t notes <id> \"<prose>\" appends, t edit <id> --section <name> --file <draft> replaces, never Edit or Write"),
    ("registry-guard", "a command naming the machine registry runs no script: read it with the Read tool, no heredoc beside its path (a script is a Write tool file)"),
];

/// The check id a refusal names, or `fallback`.
pub fn check_id_of(text: &str, fallback: &str) -> String {
    CHECK_ID.captures(text).and_then(|found| found.get(1).or_else(|| found.get(2))).map_or(fallback, |id| id.as_str()).to_string()
}

fn path(env: &Env) -> Option<String> {
    Some(jspath::join(Style::native(), &[&reap_state::state_dir(env).ok()?, FILE]))
}

fn clip(text: &str) -> String {
    let words: Vec<&str> = text.split(jstext::is_space).filter(|word| !word.is_empty()).collect();
    let units: Vec<u16> = words.join(" ").encode_utf16().take(NOTE_MAX).collect();
    String::from_utf16_lossy(&units)
}

/// Every recorded refusal and verdict, oldest first.
pub fn read_events(env: &Env) -> Vec<Value> {
    let Some(bytes) = path(env).and_then(|file| fs::read(file).ok()) else { return Vec::new() };
    String::from_utf8_lossy(&bytes).split('\n').filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn append(env: &Env, entry: Map<String, Value>) {
    if is_gate_dry_run(env) {
        return;
    }
    let Some(file) = path(env) else { return };
    let line = format!("{}\n", jstext::to_json(&Value::Object(entry)));
    let written = OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| f.write_all(line.as_bytes()));
    let entries = read_events(env);
    if written.is_ok() && entries.len() > MAX_LINES {
        let kept: String = entries[entries.len() - MAX_LINES..].iter().map(|entry| format!("{}\n", jstext::to_json(entry))).collect();
        let _ = fs::write(file, kept);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub session: String,
    /// The subagent that was refused, "" for the main thread.
    pub agent: String,
    pub check: String,
}

/// Records one refusal. One of no session is a test's and leaves nothing.
pub fn record_block(env: &Env, refusal: &Refusal, project: &str, line: &str, now_ms: i64) {
    if refusal.check.is_empty() || refusal.session.is_empty() {
        return;
    }
    let mut entry = Map::new();
    entry.insert("at".into(), Value::from(now_ms));
    entry.insert("kind".into(), Value::from("block"));
    entry.insert("session".into(), Value::from(refusal.session.as_str()));
    if !refusal.agent.is_empty() {
        entry.insert("agent".into(), Value::from(refusal.agent.as_str()));
    }
    entry.insert("check".into(), Value::from(refusal.check.as_str()));
    entry.insert("project".into(), Value::from(project));
    entry.insert("line".into(), Value::from(clip(line)));
    append(env, entry);
}

/// Records whether a check's refusal stopped reasonable work.
pub fn record_verdict(env: &Env, session: &str, check: &str, stopped: bool, note: &str, now_ms: i64) {
    if check.is_empty() {
        return;
    }
    let mut entry = Map::new();
    entry.insert("at".into(), Value::from(now_ms));
    entry.insert("kind".into(), Value::from("verdict"));
    entry.insert("session".into(), Value::from(session));
    entry.insert("check".into(), Value::from(check));
    entry.insert("stopped".into(), Value::from(stopped));
    entry.insert("note".into(), Value::from(clip(note)));
    append(env, entry);
}

/// Records the verdict an agent's report gives, once: the report is read again at each later stop of the agent.
pub fn record_reported_verdict(env: &Env, session: &str, check: &str, note: &str, now_ms: i64) {
    let kept = clip(note);
    let known = read_events(env).iter().any(|event| {
        let is = |key: &str, value: &str| event.get(key).and_then(Value::as_str) == Some(value);
        is("kind", "verdict") && is("session", session) && is("check", check) && is("note", &kept)
    });
    if !known {
        record_verdict(env, session, check, true, note, now_ms);
    }
}

/// The line a subagent's refusal opens with when the same check refused it before; `events` are those recorded before
/// this one. A subagent gets no prompts, so no reminder reaches it another way.
pub fn subagent_lead(events: &[Value], refusal: &Refusal) -> Option<String> {
    let (_, instead) = HABITS.iter().find(|(check, _)| *check == refusal.check)?;
    let same = |event: &Value, key: &str, value: &str| event.get(key).and_then(Value::as_str) == Some(value);
    let before = events.iter().any(|event| {
        same(event, "kind", "block") && same(event, "session", &refusal.session) && same(event, "agent", &refusal.agent) && same(event, "check", &refusal.check)
    });
    (!refusal.agent.is_empty() && before).then(|| format!("{instead}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn refusal(agent: &str, check: &str) -> Refusal {
        Refusal { session: "s".into(), agent: agent.into(), check: check.into() }
    }

    #[test]
    fn a_refusal_is_one_line_in_the_javascript_form() {
        let dir = TempDir::new("strict");
        let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", dir.path("reap").as_str())]);
        record_block(&env, &refusal("a1", "store-grep"), "kit", "BLOCKED:  two\tspaces", 7);
        record_block(&env, &Refusal { session: String::new(), ..refusal("", "store-grep") }, "kit", "a test's", 8);
        record_verdict(&env, "s", "store-grep", true, "a read", 9);
        let text = fs::read_to_string(dir.path("reap/gate-strictness.jsonl")).unwrap();
        assert_eq!(
            text,
            "{\"at\":7,\"kind\":\"block\",\"session\":\"s\",\"agent\":\"a1\",\"check\":\"store-grep\",\"project\":\"kit\",\"line\":\"BLOCKED: two spaces\"}\n\
             {\"at\":9,\"kind\":\"verdict\",\"session\":\"s\",\"check\":\"store-grep\",\"stopped\":true,\"note\":\"a read\"}\n"
        );
    }

    #[test]
    fn a_reported_verdict_counts_once_and_another_one_counts_too() {
        let dir = TempDir::new("strict");
        let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", dir.path("reap").as_str())]);
        let long = "a  read of its own output ".repeat(20);
        for (session, check, note) in [("s", "a", &*long), ("s", "a", &long), ("s", "a", "another"), ("s", "b", &long), ("t", "a", &long)] {
            record_reported_verdict(&env, session, check, note, 9);
        }
        assert_eq!(read_events(&env).len(), 4);
    }

    #[test]
    fn a_dry_run_records_nothing() {
        let dir = TempDir::new("strict");
        let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", dir.path("reap").as_str()), ("CLAUDE_KIT_GATE_DRY_RUN", "1")]);
        record_block(&env, &refusal("", "store-grep"), "kit", "x", 7);
        assert!(read_events(&env).is_empty());
    }

    #[test]
    fn a_subagents_second_refusal_by_a_habit_check_opens_with_the_replacement() {
        let dir = TempDir::new("strict");
        let env = Env::from_pairs([("CLAUDE_KIT_REAP_STAMP_DIR", dir.path("reap").as_str())]);
        let first = refusal("a1", "store-grep");
        assert_eq!(subagent_lead(&read_events(&env), &first), None);
        record_block(&env, &first, "kit", "x", 7);
        assert_eq!(subagent_lead(&read_events(&env), &first).as_deref(), Some("A .ai/ item: q show <id> [<id> ...]."));
        for other in [refusal("a2", "store-grep"), refusal("", "store-grep"), refusal("a1", "no-habit")] {
            assert_eq!(subagent_lead(&read_events(&env), &other), None, "{other:?}");
        }
    }

    #[test]
    fn a_refusal_names_its_check_in_either_form() {
        assert_eq!(check_id_of("To exclude from this check (id: store-grep) add", "x"), "store-grep");
        assert_eq!(check_id_of("not checked (check-id source-shell-write)", "x"), "source-shell-write");
        assert_eq!(check_id_of("nothing named", "query-gate"), "query-gate");
    }
}
