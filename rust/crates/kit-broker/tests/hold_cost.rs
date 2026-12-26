//! What the write-time hold check costs when no build holds the file: the walk for an unreachable source reads a whole
//! crate, so it waits for a hold.

use std::cell::Cell;

use kit_base::Env;
use kit_broker::slots::build_write_hold::{compiling_holds, HoldContext};
use serde_json::json;

const NOW: i64 = 1_767_323_045_678;

#[test]
fn a_crate_is_walked_only_when_a_build_holds_the_file() {
    let env = Env::from_process();
    let walked = Cell::new(0);
    let unreachable = |_: &str| {
        walked.set(walked.get() + 1);
        false
    };
    let cwd = std::env::temp_dir().to_string_lossy().trim_end_matches(['/', '\\']).to_string();
    let at = HoldContext { cwd: &cwd, env: &env, kit_root: "", now_ms: NOW, unreachable: &unreachable };
    let file = format!("{cwd}/held/src/part.rs");
    let elsewhere = [json!({ "scope": [format!("{cwd}/other")] })];
    assert!(compiling_holds(&file, Some(&elsewhere), at).expect("read").is_empty());
    assert_eq!(walked.get(), 0);
    let here = [json!({ "scope": [format!("{cwd}/held")] })];
    assert_eq!(compiling_holds(&file, Some(&here), at).expect("read").len(), 1);
    assert_eq!(walked.get(), 1);
}
