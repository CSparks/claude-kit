//! The gate on throwaway repos. A command is data in a payload and is never run; the only programs run are the git that
//! builds a fixture and the git the gate asks.

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_destructive_gate::list::{listed, LIST};
use hook_destructive_gate::CHECK;
use kit_base::Env;
use serde_json::json;

struct Project {
    temp: TempDir,
}

impl Project {
    /// A committed project with `src/a.rs` and `lib/b.rs`, build output, and a folder of its own that stands for temp.
    fn new() -> Project {
        let project = Project { temp: TempDir::new("destructive") };
        for (file, text) in [
            ("repo/.ai/config.yml", "x\n"),
            ("repo/src/a.rs", "a\n"),
            ("repo/lib/b.rs", "b\n"),
            ("repo/.gitignore", "target/\nsecrets/\nnode_modules/\n"),
            ("repo/target/out.bin", "o\n"),
            ("tmp/keep", ""),
        ] {
            project.temp.write(file, text);
        }
        project.git(&["init", "-q", "-b", "main"]);
        project.git(&["add", "."]);
        project.git(&["commit", "-qm", "one"]);
        project
    }

    fn git(&self, args: &[&str]) {
        let done = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(self.temp.path("repo"))
            .output()
            .expect("git");
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    fn call(&self, tool: &str, command: &str) -> TestCall {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": { "command": command } });
        let machine = Env::from_process();
        let mut call = TestCall::new(payload).cwd(&self.temp.path("repo")).env("TEMP", &self.temp.path("tmp"));
        call = call.env("TMPDIR", &self.temp.path("tmp"));
        for name in ["PATH", "PATHEXT", "SystemRoot", "windir", "ComSpec"] {
            if let Some(value) = machine.get(name) {
                call = call.env(name, value);
            }
        }
        call
    }

    fn refusal(&self, tool: &str, command: &str) -> Option<String> {
        self.call(tool, command).run(CHECK).expect("a verdict").refusal
    }

    #[track_caller]
    fn refused(&self, commands: &[&str]) {
        for command in commands {
            assert!(self.refusal("Bash", command).is_some(), "passed: {command}");
        }
    }

    #[track_caller]
    fn passed(&self, commands: &[&str]) {
        for command in commands {
            assert_eq!(self.refusal("Bash", command), None, "{command}");
        }
    }
}

const DISCARDS: &[&str] = &[
    "git reset --hard",
    "git -C . reset --hard HEAD",
    "cd src && git reset -q --hard",
    "echo x; sudo git reset --hard",
    "git checkout -- .",
    "git checkout .",
    "git checkout HEAD -- src",
    "git checkout -f main",
    "git checkout src/a.rs",
    "git restore src/a.rs",
    "git restore --source=HEAD --staged --worktree .",
];

#[test]
fn a_discard_over_uncommitted_files_is_refused_and_names_them() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(DISCARDS);
    let text = project.refusal("Bash", "git reset --hard").expect("refused");
    assert!(text.contains("src/a.rs") && text.contains("Safe way:") && text.contains("destructive-command"), "{text}");
}

#[test]
fn a_discard_with_nothing_uncommitted_in_its_scope_passes() {
    let project = Project::new();
    project.passed(DISCARDS);
    project.temp.write("repo/lib/b.rs", "changed\n");
    project.temp.write("repo/src/new.rs", "new\n");
    project.passed(&[
        "git checkout -- src",
        "git restore src",
        "git restore --staged .",
        "git checkout main",
        "git checkout -b topic",
    ]);
    project.git(&["add", "lib/b.rs"]);
    project.passed(&["git restore lib", "git checkout -- lib"]);
    project.refused(&["git checkout HEAD -- lib", "git reset --hard"]);
}

#[test]
fn clean_is_judged_by_what_its_dry_run_lists() {
    let project = Project::new();
    project.passed(&["git clean -fd", "git clean -fdX", "git clean -n"]);
    project.temp.write("repo/src/new.rs", "new\n");
    project.refused(&["git clean -f src", "git clean -fd", "git clean -xfd", "git clean --force -d"]);
    project.passed(&["git clean -fd lib", "git clean -nfd", "git clean -fd -e new.rs"]);
}

#[test]
fn a_stash_is_refused_only_when_there_is_one() {
    let project = Project::new();
    project.passed(&["git stash drop", "git stash clear"]);
    project.temp.write("repo/src/a.rs", "changed\n");
    project.git(&["stash"]);
    project.refused(&["git stash drop", "git stash clear", "git stash drop stash@{0}"]);
    project.passed(&["git stash", "git stash list", "git stash pop"]);
}

#[test]
fn a_forced_push_is_refused() {
    let project = Project::new();
    project.refused(&[
        "git push --force",
        "git push -f origin main",
        "git push --force-with-lease",
        "git push origin +main",
        "git push --mirror",
    ]);
    project.passed(&["git push", "git push -u origin main", "git push --force --dry-run", "git push --follow-tags"]);
}

#[test]
fn a_recursive_delete_is_refused_when_the_folder_holds_what_git_cannot_bring_back() {
    let project = Project::new();
    project.passed(&["rm -rf src", "rm -r lib src", "rm -rf missing"]);
    project.temp.write("repo/src/new.rs", "new\n");
    project.temp.write("repo/secrets/key", "k\n");
    project.refused(&["rm -rf src", "rm -fr ./src", "rm --recursive src", "rm -rf secrets", "rm -rf s*", "rm -rf *"]);
    project.passed(&["rm -rf lib", "rm -rf target", "rm src/new.rs", "rm -rf \"$OUT\"", "rm -rf ../tmp", "rmdir lib"]);
    project.refused(&["rm -rf .git", "rm -rf .", "rm -rf ../repo"]);
    for command in ["Remove-Item -Recurse -Force src", "Remove-Item lib,src -r", "rd -Recurse src", "cmd /c \"rmdir /s /q src\""] {
        assert!(project.refusal("PowerShell", command).is_some(), "passed: {command}");
    }
    assert_eq!(project.refusal("PowerShell", "Remove-Item src/new.rs -Force"), None);
}

#[test]
fn text_that_names_a_listed_command_passes_and_so_does_a_line_that_cannot_be_read() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.passed(&[
        "echo git reset --hard",
        "grep -rn 'git push --force' docs",
        "git commit -m \"never git reset --hard; rm -rf src\"",
        "git commit -F - <<'EOF'\ngit reset --hard\nrm -rf src\nEOF",
        "git log # git reset --hard",
        "git reset --hard 'oops",
        "cd \"$S\" && git reset --hard",
    ]);
}

#[test]
fn a_repo_without_the_work_store_is_left_alone() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    std::fs::remove_dir_all(project.temp.path("repo/.ai")).expect("fixture");
    project.passed(&["git reset --hard", "git push --force", "rm -rf src"]);
}

#[test]
fn the_list_grows_only_on_purpose() {
    let names: Vec<&str> = LIST.iter().map(|entry| entry.name).collect();
    assert_eq!(
        names,
        [
            "git reset --hard",
            "git clean -f",
            "git checkout over uncommitted files",
            "git restore over uncommitted files",
            "git stash drop/clear",
            "a forced push",
            "a recursive delete",
        ]
    );
}

#[test]
fn an_ordinary_call_starts_no_program() {
    let project = Project::new();
    let command = "cd src && cargo build -p a 2>&1 | tail -20; git status --short; rm -f out.log";
    assert!(listed(command, "Bash", ".", &Env::default()).is_empty());
    let mut budget = CHECK.budget();
    budget.starts = 0;
    let verdict = project.call("Bash", command).assert_within(CHECK, budget);
    assert_eq!(verdict.expect("a verdict").refusal, None);
}
