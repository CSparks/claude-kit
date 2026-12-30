//! A capture is on record as a verb's own write, so the check of shell calls does not name it as one by hand.

use hook_core::testing::TempDir;
use kit_base::clock::Clock;
use kit_base::Env;
use kit_store::command::Call;
use kit_store::store_writes::{stamp_of, verbs_left};
use kit_store::turn_state::TurnStore;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

#[test]
fn a_capture_is_on_record_as_a_verbs_own_write() {
    let dir = TempDir::new("cap-records");
    dir.write("repo/.ai/config.yml", "ids:\n  key: \"TST\"\n  pad: 3\n");
    dir.write("registry.json", "{}");
    let mut env = Env::from_process();
    for (name, at) in [("CLAUDE_KIT_REGISTRY", "registry.json"), ("CLAUDE_KIT_TURN_STATE", "turns"), ("CLAUDE_KIT_DB", "work.db"), ("CLAUDE_HOME", "home")] {
        env.set(name, &dir.path(at));
    }
    let now = Clock::system().now_ms;
    let answer = kit_cap::run(&Call::new(vec!["a thought".to_string()], dir.path("repo"), env.clone(), KIT.to_string(), now)).expect("an answer");
    assert_eq!(answer.code, 0, "{answer:?}");
    let mut inbox = std::fs::read_dir(dir.path("repo/.ai/inbox")).expect("the inbox").flatten();
    let file = inbox.next().expect("the capture").path().to_string_lossy().into_owned();
    assert!(inbox.next().is_none());
    assert!(verbs_left(&TurnStore::of(&env), &file, None, stamp_of(&file), now));

    // Two of one minute that begin alike are two files, and the second is told by its own name.
    let first = "the gate of the northern yard squeaks whenever the wind";
    let told = |end: &str| {
        let answer = kit_cap::run(&Call::new(vec![format!("{first} {end}")], dir.path("repo"), env.clone(), KIT.to_string(), now)).expect("an answer");
        assert_eq!(answer.code, 0, "{answer:?}");
        answer.stdout
    };
    let said = [told("turns"), told("dies")];
    let mut kept: Vec<(String, String)> = std::fs::read_dir(dir.path("repo/.ai/inbox"))
        .expect("the inbox")
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(entry.path()).expect("a capture")))
        .filter(|(_, text)| text.contains(first))
        .collect();
    kept.sort_by_key(|(name, _)| name.len());
    let [(one, turns), (two, dies)] = &kept[..] else { panic!("{kept:?}") };
    assert!(turns.contains("wind turns") && dies.contains("wind dies") && two.ends_with("-2.md"), "{kept:?}");
    assert!(said[0].contains(one) && said[1].contains(two), "{said:?}");
}
