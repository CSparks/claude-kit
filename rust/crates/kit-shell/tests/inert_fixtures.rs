//! The cases of the kit-runtime-script and move-lines JavaScript tests that need folders of their own, built under the
//! test target folder. The command strings are data and are never run.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kit_base::Env;
use kit_shell::inert::kit_led::{kit_led, KitCall};
use kit_shell::inert::kit_runtime_script::is_kit_runtime_script;
use kit_shell::inert::move_lines_call::move_lines_call;
use kit_store::turn_state::TurnStore;

fn fixture(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a fixture folder");
    dir
}

fn put(dir: &Path, file: &str) -> String {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    fs::write(&path, "// fixture\n").expect("a file");
    path.to_string_lossy().into_owned()
}

#[test]
fn only_a_published_store_script_is_a_kit_runtime_script() {
    let base = fixture("runtime-script");
    let runtime = base.join("runtime");
    let here = base.to_string_lossy().into_owned();
    let env = Env::from_pairs([("CLAUDE_KIT_RUNTIME", runtime.to_str().expect("utf-8")), ("HOME", here.as_str())]);
    for copy in ["abc1234", "current"] {
        let script = put(&runtime, &format!("{copy}/scripts/model-refresh.mjs"));
        assert!(is_kit_runtime_script(&script, &here, &env), "{script}");
    }
    assert!(is_kit_runtime_script("$HOME/runtime/abc1234/scripts/model-refresh.mjs", &here, &env));
    for lookalike in [
        "runtime/notasha/scripts/model-refresh.mjs",
        "runtime/abc1234/sub/scripts/model-refresh.mjs",
        "runtime-evil/abc1234/scripts/model-refresh.mjs",
        "runtime/abc1234/scripts/restore-tree.mjs",
        "project/scripts/model-refresh.mjs",
    ] {
        let script = put(&base, lookalike);
        assert!(!is_kit_runtime_script(&script, &here, &env), "{script}");
    }
    assert!(!is_kit_runtime_script("$KIT/scripts/model-refresh.mjs", &here, &env));
}

#[test]
fn move_lines_is_a_kit_verb_only_inside_its_guard() {
    let repo = fixture("move-lines-repo");
    for file in ["src/a.rs", "src/untracked.rs", ".ai/x.rs", "hooks/h.mjs", "notes.md", "tools/move-lines.mjs"] {
        put(&repo, file);
    }
    let git = |args: &[&str]| {
        let status = Command::new("git").args(args).current_dir(&repo).status().expect("git runs");
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "src/a.rs", ".ai/x.rs", "hooks/h.mjs", "notes.md", "tools/move-lines.mjs"]);
    let cwd = repo.to_string_lossy().into_owned();
    let env = Env::from_process();
    let turns = TurnStore { dir: cwd.clone(), uid: None, dry_run: true };
    let kit_root = fixture("move-lines-kit").to_string_lossy().into_owned();
    let call = KitCall { cwd: &cwd, kit_root: &kit_root, env: &env, turns: &turns };
    let problem = |command: &str| move_lines_call(command, &call).expect("a move-lines call").problem;

    assert_eq!(problem("move-lines src/a.rs 1=src/b.rs"), "");
    assert!(kit_led("move-lines src/a.rs 1=src/b.rs", &call));
    for (command, reason) in [
        ("move-lines src/a.rs 1=.ai/y.rs", "config or settings file"),
        ("move-lines .ai/x.rs 1=src/b.rs", "config or settings file"),
        ("move-lines src/a.rs 1=../b.rs", "outside the git root"),
        ("move-lines notes.md 1=src/b.rs", "not a hand-authored source path"),
        ("move-lines src/none.rs 1=src/b.rs", "does not exist"),
        ("./move-lines src/a.rs 1=src/b.rs", "not the kit verb"),
        ("node tools/move-lines.mjs src/a.rs 1=src/b.rs", "not the kit verb"),
        ("move-lines src/a.rs", "usage"),
    ] {
        let found = problem(command);
        assert!(found.contains(reason), "{command}: {found}");
        assert!(!kit_led(command, &call), "{command}");
    }
    let untracked = problem("move-lines src/untracked.rs 1=src/b.rs");
    assert!(untracked.contains("neither tracked by git"), "{untracked}");
    assert!(move_lines_call("q code move", &call).is_none());
    assert!(move_lines_call("git status", &call).is_none());
}
