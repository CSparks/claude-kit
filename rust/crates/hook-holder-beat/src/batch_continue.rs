//! An edit that continues a batch whose earlier edits already landed passes a build hold (hooks/lib/batch-continue.mjs):
//! the build began after them, so it compiles the half state either way, and refusing the rest leaves the crate half
//! edited.

use hook_file_rules::crate_checks::crate_dir_of;
use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::slots::write_window::BATCH_IDLE_S;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::tool_writes::{same_writer_id, writer_agent};
use kit_store::turn_state::TurnStore;
use serde_json::Value;

const MS_PER_SECOND: i64 = 1000;
const BUILD_START_SLACK_MS: i64 = 5000;

pub struct Batch<'a> {
    pub tree: &'a str,
    pub file: &'a str,
    pub writer: &'a str,
    pub hold: &'a Value,
    pub now_ms: i64,
}

pub fn continues_landed_batch(batch: &Batch, turns: &TurnStore, env: &Env) -> bool {
    let Batch { tree, file, writer, hold, now_ms } = *batch;
    let crate_dir = if writer.is_empty() { String::new() } else { crate_dir_of(file) };
    // A hold's time is written with a zone, so no local offset applies.
    let Some(built_at) = hold.get("ts").and_then(Value::as_str).and_then(|ts| date_parse(ts, 0)) else { return false };
    if crate_dir.is_empty() {
        return false;
    }
    let manifest = repo_relative(&jspath::join(Style::native(), &[&crate_dir, "Cargo.toml"]), env);
    let prefix = manifest.strip_suffix("Cargo.toml").unwrap_or("");
    // Every line that can match names the writer's agent, or the writer itself on the main thread.
    let needle = Some(writer_agent(writer)).filter(|agent| !agent.is_empty()).unwrap_or(writer);
    turns.read_records_containing(tree, "toolwrites", needle).iter().any(|record| {
        let text = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or("");
        let at = record.get("ts").and_then(Value::as_i64).unwrap_or(0);
        !text("w").is_empty()
            && same_writer_id(text("w"), writer)
            && text("p").replace('\\', "/").starts_with(prefix)
            && now_ms - at <= BATCH_IDLE_S as i64 * MS_PER_SECOND
            && at <= built_at + BUILD_START_SLACK_MS
            && content_hash_of(tree, text("p")) == text("h")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use kit_store::tool_writes::writer_id;
    use serde_json::json;

    const BUILT: &str = "2026-12-27T10:00:00.000Z";

    #[test]
    fn a_batch_is_continued_by_the_writer_of_its_landed_edit_and_by_no_other() {
        let temp = TempDir::new("batch-continue");
        temp.write("repo/.git/HEAD", "ref: refs/heads/main\n");
        temp.write("repo/a/Cargo.toml", "[package]\n");
        let file = temp.write("repo/a/src/lib.rs", "pub fn one() {}\n");
        let tree = file.strip_suffix("a/src/lib.rs").expect("in the repo").trim_end_matches(['/', '\\']).to_string();
        let turns = TurnStore { dir: format!("{tree}-state"), uid: None, dry_run: false };
        let env = Env::from_process();
        let built_at = date_parse(BUILT, 0).expect("a time");
        let hold = json!({ "ts": BUILT });
        let continues = |writer: &str| {
            let batch = Batch { tree: &tree, file: &file, writer, hold: &hold, now_ms: built_at + MS_PER_SECOND };
            continues_landed_batch(&batch, &turns, &env)
        };
        let [main, agent] = [writer_id("s1", ""), writer_id("s1", "a1")];
        for writer in [&main, &agent] {
            assert!(!continues(writer), "{writer}");
            let h = content_hash_of(&tree, "a/src/lib.rs");
            turns.append_record(&tree, "toolwrites", &json!({ "p": "a/src/lib.rs", "h": h, "ts": built_at, "w": writer }));
            assert!(continues(writer), "{writer}");
        }
        // A subagent is one writer whichever session resumed it.
        assert!(continues(&writer_id("s2", "a1")));
        assert!(!continues(&writer_id("s2", "")) && !continues(&writer_id("s1", "a2")));
    }
}
