//! A hint on an edit counts the other edits of its message, and names a caller only for a call the change breaks
//! (KIT-T2658).

use hook_broken_crate_notice::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::{json, Value};

const MASK: &str = "crates/a/src/mask.rs";
const HILL: &str = "crates/a/src/hill.rs";
const OLD: &str = "pub fn shrunk(self, inside: &[bool], rings: u32) -> u32 {";
const LONGER: &str = "pub fn shrunk(self, inside: &[bool], rings: u32, past_edge: bool) -> u32 {";
const CALLS: &str = "fn go() {\n    size.shrunk(&rim, rings);\n}\n";

struct Batch {
    dir: TempDir,
    /// File, old text and new text of each edit, in the order sent.
    edits: Vec<(&'static str, &'static str, &'static str)>,
}

impl Batch {
    fn new(edits: &[(&'static str, &'static str, &'static str)]) -> Self {
        let dir = TempDir::new("batch-hints");
        for (file, text) in [(".git/HEAD", "ref: refs/heads/main\n"), (".git/objects/x", ""), (".git/refs/x", ""), (".ai/config.yml", "\n")] {
            dir.write(&format!("repo/{file}"), text);
        }
        dir.write(&format!("repo/{MASK}"), &format!("impl Size {{\n    {OLD}\n        1\n    }}\n}}\n"));
        dir.write(&format!("repo/{HILL}"), CALLS);
        dir.write("session.jsonl", "{}\n");
        Self { dir, edits: edits.to_vec() }
    }

    fn input(&self, at: usize) -> Value {
        let (file, old, new) = self.edits[at];
        json!({ "file_path": self.dir.path(&format!("repo/{file}")), "old_string": old, "new_string": new })
    }

    /// The transcript as it stands once `answered` calls have their results.
    fn record(&self, answered: usize) {
        let sent = (0..self.edits.len()).map(|at| {
            json!({ "type": "assistant", "message": { "id": "M1", "content": [{ "type": "tool_use", "id": format!("T{at}"), "name": "Edit", "input": self.input(at) }] } })
        });
        let results = (0..answered).map(|at| json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": format!("T{at}"), "content": "ok" }] } }));
        let rows: Vec<String> = sent.chain(results).map(|row| row.to_string()).collect();
        self.dir.write("session.jsonl", &format!("{}\n", rows.join("\n")));
    }

    fn answer(&self, tool: &str, id: &str, input: Value) -> String {
        let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": tool, "session_id": "S1", "tool_use_id": id,
            "transcript_path": self.dir.path("session.jsonl"), "tool_input": input });
        let call = TestCall::new(payload).cwd(&self.dir.path("repo")).env("CLAUDE_KIT_TURN_STATE", &self.dir.path("state"))
            .env("CLAUDE_KIT_BUILD_SLOT_DIR", &self.dir.path("slots")).build();
        CHECK.run(&call).unwrap().context.unwrap_or_default()
    }

    /// What each edit is told as the harness runs them: it writes the message to the transcript only once the first edit
    /// is answered. Behind them, what the next call is told.
    fn told(&self) -> Vec<String> {
        let mut told = Vec::new();
        for (at, (file, old, new)) in self.edits.iter().enumerate() {
            let path = format!("repo/{file}");
            let text = std::fs::read_to_string(self.dir.path(&path)).unwrap();
            assert!(text.contains(old), "{old}");
            self.dir.write(&path, &text.replacen(old, new, 1));
            told.push(self.answer("Edit", &format!("T{at}"), self.input(at)));
            self.record(at + 1);
        }
        told.push(self.answer("Read", "T99", json!({})));
        told
    }
}

fn claims(told: &[String]) -> Vec<usize> {
    let claims = |text: &String| text.contains("changed its signature") || text.contains("neither declares nor imports");
    told.iter().enumerate().filter(|(_, text)| claims(text)).map(|(at, _)| at).collect()
}

#[test]
fn a_caller_or_a_constant_that_follows_in_the_message_is_not_claimed() {
    let moved = Batch::new(&[(MASK, OLD, LONGER), (HILL, "rings)", "rings, false)")]).told();
    assert!(claims(&moved).is_empty(), "{moved:?}");
    let declared = Batch::new(&[(HILL, "go() {", "go() {\n    MOUNDS;"), (HILL, "fn go", "const MOUNDS: u32 = 4;\nfn go")]).told();
    assert!(claims(&declared).is_empty(), "{declared:?}");
}

#[test]
fn a_caller_moved_earlier_in_the_message_is_not_claimed() {
    let told = Batch::new(&[(HILL, "rings)", "rings, false)"), (MASK, OLD, LONGER)]).told();
    assert!(claims(&told).is_empty(), "{told:?}");
}

/// The first edit cannot see the rest of its message, so what stays true is told at the writer's next call.
#[test]
fn what_the_message_leaves_broken_is_told_once_at_the_next_call() {
    let told = Batch::new(&[(MASK, OLD, LONGER), (HILL, "fn go", "fn went")]).told();
    assert_eq!(claims(&told), [1], "{told:?}");
    assert!(told[1].contains("`shrunk`") && told[1].contains("src/hill.rs"), "{told:?}");
    let alone = Batch::new(&[(HILL, "go() {", "go() {\n    MOUNDS;")]).told();
    assert_eq!(claims(&alone), [1], "{alone:?}");
    assert!(alone[1].contains("MOUNDS"), "{alone:?}");
}

#[test]
fn a_parameters_new_name_or_another_types_method_is_no_break() {
    let renamed = Batch::new(&[(MASK, OLD, "pub fn shrunk(self, cells: &[bool], rings: u32) -> u32 {")]).told();
    assert!(claims(&renamed).is_empty(), "{renamed:?}");
    let other = Batch::new(&[(MASK, OLD, LONGER)]);
    for theirs in ["held.shrunk(40)", "shrunk(&rim, rings)", "size.shrunk(&rim, [1, 2], \"a, b\")"] {
        other.dir.write(&format!("repo/{HILL}"), &format!("fn go() {{\n    {theirs};\n}}\n"));
        other.dir.write(&format!("repo/{MASK}"), OLD);
        other.dir.write("session.jsonl", "{}\n");
        let told = other.told();
        assert!(claims(&told).is_empty(), "{theirs}: {told:?}");
    }
    for broken in ["Size::shrunk(size, &rim, rings)", "size.shrunk(&rim, [1, 2],)", "size.shrunk(&rim, |a, b| a)"] {
        other.dir.write(&format!("repo/{HILL}"), &format!("fn go() {{\n    {broken};\n}}\n"));
        other.dir.write(&format!("repo/{MASK}"), OLD);
        other.dir.write("session.jsonl", "{}\n");
        assert_eq!(claims(&other.told()), [1], "{broken}");
    }
}

/// With as many arguments as before, only an edit of the call shows that it follows.
#[test]
fn a_changed_type_is_told_of_callers_the_message_leaves_alone() {
    let typed = "pub fn shrunk(self, inside: &[bool], rings: [i32; 4]) -> u32 {";
    assert_eq!(claims(&Batch::new(&[(MASK, OLD, typed)]).told()), [1]);
    let followed = Batch::new(&[(MASK, OLD, typed), (HILL, "shrunk(&rim, rings)", "shrunk(&rim, all)")]).told();
    assert!(claims(&followed).is_empty(), "{followed:?}");
}
