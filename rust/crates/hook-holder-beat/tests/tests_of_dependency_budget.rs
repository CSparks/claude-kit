//! Following a crate's `mod` lines looks for every file they may name. One judgement of an edit does it once, however many
//! builds have the crate as a dependency and however often it looks at them (KIT-T2715).

mod game;

use hook_core::testing::TempDir;
use kit_base::Env;
use kit_broker::slots::build_write_hold::{compiling_holds, hold_beside_tests, HoldContext};
use kit_broker::slots::test_module::walks;
use serde_json::{json, Value};

const NOW: i64 = 1_767_323_045_678;
const BUILDS: usize = 3;

/// One test, since the count is the whole process's.
#[test]
fn one_judgement_follows_the_modules_once_for_all_builds_and_looks() {
    let temp = TempDir::new("dependency-budget");
    temp.write("ui/Cargo.toml", "[package]\nname = \"ui\"\n");
    temp.write("ui/src/lib.rs", "#[cfg(test)]\nmod checks;\n");
    temp.write("ui/src/checks.rs", "");
    let (cwd, source, file, env) = (temp.path("."), temp.path("ui/src"), temp.path("ui/src/checks.rs"), Env::from_process().for_event());
    let builds: Vec<Value> = vec![json!({ "scope": [&source], "scopeVia": { &source: "game -> ui" } }); BUILDS];
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: "", now_ms: NOW, unreachable: &|_| false };
    let before = walks();
    for _ in 0..2 {
        assert!(compiling_holds(&file, Some(&builds), at).unwrap().is_empty());
        assert!(hold_beside_tests(&file, &builds, at).is_some());
    }
    assert_eq!(walks() - before, 1);

    // A wait judges again at a later time, and sees what was written since.
    temp.write("ui/src/lib.rs", "pub mod checks;\n");
    assert_eq!(compiling_holds(&file, Some(&builds), HoldContext { now_ms: NOW + 1, ..at }).unwrap().len(), BUILDS);
    assert_eq!(walks() - before, 2);

    // The whole check, with a source of the library and builds that run what they compiled: two looks at each of them.
    let game = game::Crate::new("dependency-budget-edit");
    game.build_with(&[("phase", "running")]);
    let mut build: Value = serde_json::from_slice(&std::fs::read(game.temp.path("slots/slot-000")).unwrap()).unwrap();
    let source = game.temp.path("repo/src");
    build["scope"] = json!([source]);
    build["scopeVia"] = json!({ source: "other -> game" });
    for slot in 0..BUILDS {
        game.temp.write(&format!("slots/slot-{slot:03}"), &build.to_string());
    }
    let before = walks();
    assert_eq!(game.edit("a", "src/f1.rs", 0).refusal, None);
    assert_eq!(walks() - before, 1);
}
