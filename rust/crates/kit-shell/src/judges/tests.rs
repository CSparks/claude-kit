use kit_base::{Clock, Env};
use kit_store::checkout_holder::{Claim, Holders};
use serde_json::{json, Map, Value};

use super::heredoc::heredoc_after;
use super::redirect_operands::without_redirects;
use super::search_log::{log_search, search_log_path};
use super::shell_claims::{claimable_paths, Claimable};

const NOW: i64 = 1_798_106_400_123;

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
    log_search("/some/repo", &row, &env, Clock::fixed(NOW, 0));
    let text = std::fs::read_to_string(&path).expect("the log");
    assert_eq!(text, "{\"ts\":\"2026-12-24T10:00:00.123Z\",\"tool\":\"Grep\",\"blocked\":true}\n");
}

fn claim_folder(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        if path.is_dir() { claim_folder(&path) } else { Some(dir.to_path_buf()) }
    })
}

#[test]
fn an_unreadable_claim_leaves_nothing_to_claim() {
    let tree = scratch("claims-tree");
    let env = Env::from_process();
    let holders = Holders { dir: scratch("claims-holders") };
    holders.claim_file(&Claim { tree: &tree, session: "other", rel: "held.rs", now_ms: NOW, ..Claim::default() });
    let paths = ["free.rs".to_string(), "held.rs".to_string()];
    let call = Claimable {
        holders: &holders,
        tree: &tree,
        session: "me",
        agent: "",
        paths: &paths,
        moves: &[],
        now_ms: NOW,
        env: &env,
    };
    assert_eq!(claimable_paths(&call), ["free.rs"]);
    let folder = claim_folder(std::path::Path::new(&holders.dir)).expect("the claim's folder");
    std::fs::write(folder.join("torn.json"), "{").expect("a torn entry");
    assert!(claimable_paths(&call).is_empty());
}
