use kit_base::{Clock, Env};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Map, Value};

use super::delete_guidance::{delete_guidance, Refused};
use super::delete_judge::{Judge, LiveWriters, Removal};
use super::heredoc::heredoc_after;
use super::owns_untracked_file::refusal as r;
use super::redirect_operands::without_redirects;
use super::search_log::{log_search, search_log_path};

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("kit-judges-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir.to_str().expect("a text path").to_string()
}

#[test]
fn heredoc_offsets_are_utf16_units() {
    let found = heredoc_after("é <<EOF\nbody\nEOF\n", 0).expect("a heredoc");
    assert_eq!((found.at, found.start, found.end, found.body.as_str()), (2, 8, 12, "body"));
    assert!(heredoc_after("cat <<<word", 0).is_none());
}

#[test]
fn redirects_leave_the_operands() {
    let tokens = ["grep", "-c", "x", "<in.log", "2>/dev/null", ">", "out", "2>&1", "<", "other"];
    assert_eq!(without_redirects(&tokens), ["grep", "-c", "x", "in.log", "other"]);
}

#[test]
fn a_search_row_is_one_line_with_the_stamp_first() {
    let dir = scratch("log");
    let env = Env::from_pairs([("CLAUDE_KIT_SEARCH_LOG_DIR", dir.as_str())]);
    let row: Map<String, Value> = [("tool".to_string(), json!("Grep")), ("blocked".to_string(), json!(true))].into_iter().collect();
    let path = search_log_path("/some/repo", &env);
    let _ = std::fs::remove_file(&path);
    log_search("/some/repo", &row, &env, Clock::fixed(1_798_106_400_123, 0));
    let text = std::fs::read_to_string(&path).expect("the log");
    assert_eq!(text, "{\"ts\":\"2026-12-24T10:00:00.123Z\",\"tool\":\"Grep\",\"blocked\":true}\n");
}

struct Registry(Option<Vec<String>>);

impl LiveWriters for Registry {
    fn file_holders(&self, _: &str, _: &str, _: &str) -> std::io::Result<Vec<String>> {
        self.0.clone().ok_or_else(|| std::io::Error::other("unreadable"))
    }
    fn writers_for(&self, root: &str, rel: &str, caller: &str) -> std::io::Result<Vec<String>> {
        self.file_holders(root, rel, caller)
    }
    fn other_writers(&self, root: &str, caller: &str) -> std::io::Result<Vec<String>> {
        self.file_holders(root, "", caller)
    }
}

#[test]
fn a_sweep_passes_only_while_no_other_writer_is_live() {
    let env = Env::from_process();
    let turns = TurnStore { dir: scratch("turns"), uid: None, dry_run: true };
    let judge = |registry: &Registry, found: Removal| {
        Judge { turns: &turns, writers: registry, env: &env }.delete_judgement(&found, "", "", "s|")
    };
    let sweep = Removal { sweep: true, ..Removal::default() };
    assert_eq!(judge(&Registry(Some(Vec::new())), sweep).expect("read"), "");
    assert_eq!(judge(&Registry(Some(vec!["w".into()])), sweep).expect("read"), r::SWEEP);
    assert!(judge(&Registry(None), sweep).is_err());
    let unresolved = Removal { unresolved: true, ..Removal::default() };
    assert_eq!(judge(&Registry(None), unresolved).expect("read"), r::UNRESOLVED);
}

#[test]
fn an_unknown_refusal_has_no_guidance() {
    assert_eq!(delete_guidance("other", &Refused::default()), "");
}
