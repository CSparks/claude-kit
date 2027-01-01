//! An order to commit several writers' files names the tag its commit message needs (KIT-T2702).

mod common;

use common::kit_root;
use hook_dispatch_rules::gate_protocol::{gate_digest, gate_text, Protocol};
use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::tickets::gate_tokens::COMMIT_FOREIGN;

#[test]
fn the_agent_gate_and_the_digest_name_the_tag_of_a_joint_landing() {
    let env = Env::from_process();
    let root = kit_root();
    let protocol = Protocol { env: &env, kit_root: &root, clock: Clock::fixed(0, 0) };
    let text = gate_text(&protocol, "agent", None).expect("a readable table").expect("a known gate");
    let digest = gate_digest(&protocol).join("\n");
    assert!(text.contains(COMMIT_FOREIGN.form) && text.contains("in the commit message"), "{text}");
    assert_eq!(digest.matches(COMMIT_FOREIGN.form).count(), 1, "{digest}");
    assert!(COMMIT_FOREIGN.is_in("Land three writers' work [commit-foreign: a1 and a2, ordered by the coordinator]"));
    assert!(!COMMIT_FOREIGN.is_in("[commit-foreign: ]"));
}
