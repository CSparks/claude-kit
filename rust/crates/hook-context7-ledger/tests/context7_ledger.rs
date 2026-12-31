//! The cases of hooks/context7-ledger.test.mjs. Its malformed-payload cases are the core's: a payload that cannot be read
//! reaches no check.

use hook_context7_ledger::CHECK;
use hook_core::testing::{TempDir, TestCall};
use hook_core::Answer;
use serde_json::{json, Value};

const INDEX: &str = "## Index\n| Doc | Topic | Status |\n| --- | --- | --- |\n\
| _(none yet — seed by classifying generic findings out of project research)_ | | |\n\
| [Drizzle ORM](lib-drizzle.md) | schema + migrations | 🔬 |\n| lib-tanstack-query.md | caching | ✅ |\n";

const DOCS: &str = "mcp__plugin_context7_context7__query-docs";
const RESOLVE: &str = "mcp__plugin_context7_context7__resolve-library-id";

struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = TempDir::new("c7");
        dir.write("kit/research/README.md", INDEX);
        Fixture { dir }
    }

    fn fire_with_kit(&self, tool: &str, input: Value, kit: &str) -> Answer {
        TestCall::new(json!({ "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": input }))
            .env("CLAUDE_KIT_CONTEXT7_LEDGER", &self.dir.path("nested/context7-ledger.jsonl"))
            .kit_root(&self.dir.path(kit))
            .run(CHECK)
            .expect("the ledger never fails")
    }

    fn fire(&self, tool: &str, input: Value) -> Answer {
        self.fire_with_kit(tool, input, "kit")
    }

    fn rows(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.dir.path("nested/context7-ledger.jsonl")).unwrap_or_default();
        text.lines().map(|line| serde_json::from_str(line).expect("each row is JSON")).collect()
    }
}

#[test]
fn a_metered_call_appends_one_row() {
    let ledger = Fixture::new();
    let answer = ledger.fire(DOCS, json!({ "libraryId": "/vercel/next.js", "query": "app router middleware" }));
    assert_eq!(answer, Answer::pass());
    assert_eq!(ledger.rows(), [json!({ "ts": "2026-01-02T03:04:05.678Z", "tool": DOCS, "query": "/vercel/next.js | app router middleware" })]);
    ledger.fire(RESOLVE, json!({ "libraryName": "Zod", "query": "schema parsing" }));
    assert_eq!(ledger.rows().len(), 2);
    assert_eq!(ledger.rows()[1]["query"], "Zod | schema parsing");
}

#[test]
fn another_tool_leaves_no_row() {
    let ledger = Fixture::new();
    assert_eq!(ledger.fire("mcp__github__search", json!({ "query": "drizzle" })), Answer::pass());
    assert!(ledger.rows().is_empty());
}

#[test]
fn a_library_the_kit_documents_gets_a_note() {
    let ledger = Fixture::new();
    let linked = ledger.fire(RESOLVE, json!({ "libraryName": "Drizzle ORM", "query": "migrations" }));
    assert!(!linked.is_refusal() && linked.warnings.contains("research/lib-drizzle.md"), "{linked:?}");
    let bare = ledger.fire(DOCS, json!({ "libraryId": "/tanstack/query", "query": "invalidation" }));
    assert!(bare.warnings.contains("research/lib-tanstack-query.md"), "{bare:?}");
    assert_eq!(ledger.rows().len(), 2);
}

#[test]
fn with_no_document_or_no_index_the_call_is_only_recorded() {
    let ledger = Fixture::new();
    assert_eq!(ledger.fire(RESOLVE, json!({ "libraryName": "Bevy", "query": "seed the ecs findings" })), Answer::pass());
    assert_eq!(ledger.fire_with_kit(RESOLVE, json!({ "libraryName": "Drizzle ORM" }), "bare"), Answer::pass());
    assert_eq!(ledger.rows().len(), 2);
}

#[test]
fn a_long_query_is_cut_at_200_utf16_units() {
    let ledger = Fixture::new();
    ledger.fire(DOCS, json!({ "query": "🔬".repeat(150) }));
    assert_eq!(ledger.rows()[0]["query"], "🔬".repeat(100));
}
