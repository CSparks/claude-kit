//! Reading the capability table ahead changes no answer, and the prompt after it asks git for nothing.

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_riders::{read_ahead, CHECKS};
use kit_base::Env;
use serde_json::json;

/// Long past any row's evidence date, so the notice speaks.
const NOW: i64 = 2_000_000_000_000;

fn git(dir: &str, args: &[&str]) {
    let mut all = vec!["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"];
    all.extend_from_slice(args);
    let done = Command::new("git").args(all).output().expect("git");
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A published copy, named after its commit, whose registered checkout holds the kit's own table.
struct Kit(TempDir);

impl Kit {
    fn new() -> Kit {
        let temp = TempDir::new("table-ahead");
        for name in [".ai/config.yml", ".ai/model-lineup.json"] {
            let text = std::fs::read_to_string(format!("{}/../../../{name}", env!("CARGO_MANIFEST_DIR"))).expect("the kit's own file");
            temp.write(&format!("checkout/{name}"), &text);
            temp.write(&format!("abcdef0/{name}"), &text);
        }
        temp.write("game/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        temp.write("registry.json", &json!({ "projects": { "claude-kit": temp.path("checkout") }, "excluded": [] }).to_string());
        for dir in ["checkout", "game"] {
            git(&temp.path(dir), &["init", "-q", "-b", "main"]);
        }
        git(&temp.path("checkout"), &["add", "."]);
        git(&temp.path("checkout"), &["commit", "-q", "-m", "table"]);
        Kit(temp)
    }

    fn env(&self) -> Env {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_REGISTRY", &self.0.path("registry.json"));
        env.for_event()
    }

    /// The notice's answer and the programs it started.
    fn prompt(&self) -> (String, u32) {
        let temp = &self.0;
        let system = |name: &str| std::env::var(name).unwrap_or_default();
        let check = *CHECKS.iter().find(|check| check.name() == "capability-stale-notice").expect("the notice");
        let call = TestCall::new(json!({ "hook_event_name": "UserPromptSubmit", "session_id": "live", "prompt": "go on", "cwd": temp.path("game") }))
            .cwd(&temp.path("game"))
            .env("PATH", &system("PATH"))
            .env("SystemRoot", &system("SystemRoot"))
            .env("HOME", &temp.path("home"))
            .env("USERPROFILE", &temp.path("home"))
            .env("CLAUDE_KIT_REGISTRY", &temp.path("registry.json"))
            .env("CLAUDE_KIT_TURN_STATE", &temp.path("state"))
            .kit_root(&temp.path("abcdef0"))
            .now_ms(NOW)
            .build();
        let answer = check.run(&call).expect("the check runs");
        let name = std::path::PathBuf::from(temp.path("")).file_name().expect("the folder").to_string_lossy().into_owned();
        (format!("{answer:?}").replace(&name, "<temp>"), call.env.starts() + call.env.shared_starts())
    }
}

#[test]
fn a_prompt_after_reading_ahead_says_the_same_and_starts_nothing() {
    let (cold, started) = Kit::new().prompt();
    assert!(cold.contains("capability table") && started > 0, "the case meant to speak does: {started} {cold}");

    let warmed = Kit::new();
    read_ahead(&warmed.env(), &warmed.0.path("abcdef0"), NOW);
    assert!(!std::path::Path::new(&warmed.0.path("state")).exists(), "nothing is marked as said");
    let (answer, started) = warmed.prompt();
    assert_eq!(answer.replace("table-ahead", ""), cold.replace("table-ahead", ""));
    assert_eq!(started, 0);
}
