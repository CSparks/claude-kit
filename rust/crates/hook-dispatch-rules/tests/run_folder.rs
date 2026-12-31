//! Every text that tells an agent how to start a built program names `target/run` for it (KIT-T2661).

mod common;

use std::fs;

use common::kit_root;
use hook_dispatch_rules::gate_protocol::{gate_text, Protocol};
use kit_base::clock::Clock;
use kit_base::Env;

const HEADING: &str = "## Waiting on builds and tests";

#[test]
fn the_wait_rule_and_every_agent_that_carries_it_say_the_same() {
    let read = |path: &str| fs::read_to_string(path).expect(path).replace('\r', "");
    let rule = read(&format!("{}/docs/wait-rule.md", kit_root()));
    assert!(rule.contains("cp target/debug/<name>.exe target/run/<name>-<tag>.exe"), "{rule}");
    let mut carriers = 0;
    for entry in fs::read_dir(format!("{}/agents", kit_root())).expect("the agents").flatten() {
        let text = read(&entry.path().to_string_lossy());
        if text.contains(HEADING) {
            carriers += 1;
            assert!(text.contains(rule.trim_end()), "{} has another wording than docs/wait-rule.md", entry.path().display());
        }
    }
    assert!(carriers > 0);
}

#[test]
fn the_brief_rules_start_the_copy_and_not_the_built_program() {
    let env = Env::from_process();
    let root = kit_root();
    let protocol = Protocol { env: &env, kit_root: &root, clock: Clock::fixed(0, 0) };
    let text = gate_text(&protocol, "agent", None).expect("a readable table").expect("a known gate");
    assert!(text.contains("start its copy `target/run/<name>.exe`") && !text.contains("start `target/debug"), "{text}");
}
