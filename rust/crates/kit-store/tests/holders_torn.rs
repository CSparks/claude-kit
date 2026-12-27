//! A session's agents share one hold file: writes that meet must leave it readable, and a torn one already there is
//! read for the entry it leads with.

use kit_store::checkout_holder::{Beat, Holders};

const TREE: &str = "/repo";
const NOW_MS: i64 = 1_000_000;

fn holders(name: &str) -> (std::path::PathBuf, Holders) {
    let root = std::env::temp_dir().join(format!("kit-holders-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("holders").to_string_lossy().into_owned();
    (root, Holders { dir })
}

fn beat(holders: &Holders, label: &str) {
    holders.beat(&Beat { tree: TREE, session: "s1", label, now_ms: NOW_MS, ..Beat::default() });
}

#[test]
fn writes_that_meet_never_leave_an_entry_a_strict_reader_refuses() {
    let (root, holders) = holders("met");
    beat(&holders, "first");
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let holders = &holders;
            scope.spawn(move || (0..150).for_each(|turn| beat(holders, &"x".repeat(1 + (turn * (writer + 1)) % 400))));
        }
        for _ in 0..300 {
            assert_eq!(holders.live_holders(TREE, NOW_MS, true).expect("readable").len(), 1);
        }
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_torn_entry_is_read_for_the_entry_it_leads_with() {
    let (root, holders) = holders("torn");
    beat(&holders, "first");
    let file = holders.live_holders(TREE, NOW_MS, true).expect("readable")[0]["file"].as_str().expect("a path").to_string();
    let text = std::fs::read_to_string(&file).expect("written");
    std::fs::write(&file, format!("{text}ail\":1}}")).expect("torn");
    let live = holders.live_holders(TREE, NOW_MS, true).expect("readable");
    assert_eq!(live[0]["label"], "first");
    std::fs::write(&file, &text[..text.len() / 2]).expect("half");
    assert!(holders.live_holders(TREE, NOW_MS, true).is_err(), "half an entry proves nothing");
    let _ = std::fs::remove_dir_all(&root);
}
