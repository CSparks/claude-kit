//! The port and hooks/gate-digest.mjs, which also prints the standing rules when run without `--rules-apart`.

use hook_core::testing::{TempDir, TestCall};
use hook_gate_digest::{lesson_id_ranges, CHECK};
use hook_parity::{kit_root, Pair};
use serde_json::json;

/// What the JavaScript's digest leaves out (KIT-T2702).
const JOINT_LANDING: &str = "; commit-foreign: [commit-foreign: <whose files>]";

#[test]
fn the_port_prints_the_hooks_digest_without_the_rules() {
    let pair = Pair::new(|side| side.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n"));
    for source in ["compact", "startup"] {
        let report = pair.compare(CHECK, |side| json!({ "hook_event_name": "SessionStart", "source": source, "session_id": "parity", "cwd": side.repo }));
        assert_eq!(report.rust.status, report.javascript.status);
        let port = report.rust.stdout.replace(JOINT_LANDING, "");
        assert!(report.javascript.stdout.starts_with(&port), "{source}: {:?} / {port:?}", report.javascript.stdout);
        assert_eq!(report.rust.stdout.contains(JOINT_LANDING), source == "compact", "{source}");
        assert_eq!(port.is_empty(), source != "compact", "{source}");
        let rest = &report.javascript.stdout[port.len()..];
        assert!(rest.is_empty() || rest.contains("STANDING RULES"), "only the rules follow: {rest}");
    }
}

#[test]
fn consecutive_lesson_ids_are_one_range() {
    let ids: Vec<String> = ["L-R02", "L-R01", "L-R03", "L-A01", "L-A02", "nonsense"].iter().map(|s| s.to_string()).collect();
    assert_eq!(lesson_id_ranges(&ids), ["L-A01", "L-A02", "L-R01..03"]);
}

#[test]
fn a_compact_start_starts_no_program() {
    let repo = TempDir::new("digest");
    repo.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
    let event = json!({ "hook_event_name": "SessionStart", "source": "compact", "session_id": "s1" });
    let call = TestCall::new(event).cwd(&repo.path("repo")).kit_root(&kit_root());
    call.assert_within(CHECK, CHECK.budget()).expect("the check runs");
}
