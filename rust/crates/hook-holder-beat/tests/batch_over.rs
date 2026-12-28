//! A batch whose edits were refused for a running build, sent again once that build has ended (KIT-T2466).

use hook_core::testing::{TempDir, TestCall};
use hook_holder_beat::CHECK;
use kit_broker::lock::hostname;
use serde_json::json;

const SESSION: &str = "s";
const SLOT: &str = "slots/slot-000";

struct Crate {
    temp: TempDir,
}

impl Crate {
    fn new() -> Self {
        let temp = TempDir::new("holder-beat-batch");
        temp.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
        temp.write("repo/src/lib.rs", "pub mod keep;\npub mod moat;\n");
        temp.write("repo/src/keep.rs", "x();\n");
        temp.write("repo/src/moat.rs", "x();\n");
        assert!(std::process::Command::new("git").args(["init", "-q"]).arg(temp.path("repo")).status().unwrap().success());
        Self { temp }
    }

    /// Another writer's build holds the crate.
    fn build_starts(&self) {
        let repo = self.temp.path("repo");
        let hold = json!({ "host": hostname(), "pid": std::process::id(), "writer": "o|x", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": "cargo test" });
        self.temp.write(SLOT, &hold.to_string());
    }

    fn build_ends(&self) {
        std::fs::remove_file(self.temp.path(SLOT)).unwrap();
    }

    /// The refusal's text, or None when the edit passes.
    fn edit(&self, file: &str, text: &str) -> Option<String> {
        let temp = &self.temp;
        let input = json!({ "file_path": temp.path(&format!("repo/src/{file}")), "old_string": "x", "new_string": text });
        let mut call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "session_id": SESSION, "tool_input": input })).cwd(&temp.path("repo"));
        for name in ["PATH", "PATHEXT", "SystemRoot"] {
            if let Ok(value) = std::env::var(name) {
                call = call.env(name, &value);
            }
        }
        for (name, folder) in [("CLAUDE_KIT_TURN_STATE", "state"), ("CLAUDE_KIT_HOLDERS_DIR", "holders"), ("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("USERPROFILE", "home"), ("HOME", "home")] {
            call = call.env(name, &temp.path(folder));
        }
        // A limit this short leaves no time to wait: the edit is refused as at the end of a wait.
        call.env("CLAUDE_KIT_HOOK_LIMIT_MS", "1").run(CHECK).unwrap().refusal
    }
}

#[test]
fn a_lone_refused_edit_sent_again_is_not_refused_for_its_own_refusal() {
    let game = Crate::new();
    game.build_starts();
    assert!(game.edit("moat.rs", "y").expect("the build holds it").contains("check-id checkout-holder"));
    game.build_ends();
    assert_eq!(game.edit("moat.rs", "y"), None);
}

#[test]
fn the_rest_of_a_batch_stays_refused_until_its_first_refused_edit_is_sent_again() {
    let game = Crate::new();
    game.build_starts();
    assert!(game.edit("moat.rs", "first").is_some() && game.edit("keep.rs", "second").is_some());
    game.build_ends();
    for (file, text) in [("keep.rs", "second"), ("moat.rs", "a later part")] {
        assert!(game.edit(file, text).expect("half a batch").contains("KIT-T1281"));
    }
    assert_eq!(game.edit("moat.rs", "first"), None);
    assert_eq!(game.edit("keep.rs", "second"), None);
}
