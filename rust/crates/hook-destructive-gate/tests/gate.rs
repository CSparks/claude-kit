//! The gate on throwaway repos. A command is data in a payload and is never run; the only programs run are the git that
//! builds a fixture and the git the gate asks.

use std::process::Command;

use hook_core::testing::{TempDir, TestCall};
use hook_destructive_gate::list::{listed, LIST};
use hook_destructive_gate::CHECK;
use kit_base::Env;
use kit_shell::lead_command_walk::MAX_NESTING;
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

/// A test run timed in a group with its output saved is no write; a discard or delete in such a group is (KIT-T2287).
#[test]
fn a_timed_group_is_judged_by_the_command_inside_it() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.passed(&[
        "cd . && time (timeout 160 node \"C:/kit/hooks/copy.test.mjs\" > target/out.txt 2>&1); echo \"exit=$?\"; q code 'FAIL|passed|failed' --regex --dir target/out.txt | cut -c1-200 | head",
    ]);
    project.refused(&["time (git reset --hard)", "time (timeout 160 git checkout -- . > target/out.txt 2>&1)", "time (rm -rf src)"]);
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
fn a_listed_command_that_was_not_judged_in_time_is_refused() {
    let project = Project::new();
    let left = |command: &str| CHECK.at_limit(&project.call("Bash", command).build()).refusal;
    let text = left("cd src && git reset --hard").expect("refused at the limit");
    assert!(text.contains("git reset --hard could not be checked") && text.contains("Safe way:"), "{text}");
    for command in ["rm -rf src", "git clean -fd", "(cd lib && rm -rf x)"] {
        assert!(left(command).is_some(), "passed: {command}");
    }
    for command in ["cargo build", "git status", "rm -rf target", "echo git reset --hard"] {
        assert_eq!(left(command), None, "{command}");
    }
    let temp = format!("rm -rf \"{}/x\"", project.temp.path("tmp").replace('\\', "/"));
    assert_eq!(left(&temp), None);
}

#[test]
fn a_git_that_cannot_answer_refuses_the_listed_command_and_says_why() {
    let project = Project::new();
    // What a slow git leaves: too little of the check's time to ask it.
    let mut late = project.call("Bash", "git reset --hard").build();
    late.deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let text = CHECK.run(&late).expect("a verdict").refusal.expect("refused");
    assert!(text.contains("git could not say") && text.contains("no time left"), "{text}");

    project.temp.write("repo/.git/index", "damaged");
    for command in ["git reset --hard", "git clean -fd", "git checkout -- .", "rm -rf src"] {
        let text = project.refusal("Bash", command);
        assert!(text.is_some_and(|t| t.contains("git could not say")), "{command}");
    }
    project.passed(&["git status"]);
}

#[test]
fn a_star_in_powershell_takes_the_hidden_names_too() {
    let project = Project::new();
    for command in ["Remove-Item * -Recurse -Force", "Remove-Item .\\* -Recurse -Force", "ri -r -fo *"] {
        let text = project.refusal("PowerShell", command).unwrap_or_else(|| panic!("passed: {command}"));
        assert!(text.contains("the git history"), "{text}");
    }
    project.temp.write("repo/lib/.env", "k\n");
    assert!(project.refusal("PowerShell", "Remove-Item lib\\* -Recurse").is_some_and(|t| t.contains("lib/.env")));
    for command in ["Remove-Item target\\* -Recurse -Force", "Remove-Item src\\* -Recurse -Force"] {
        assert_eq!(project.refusal("PowerShell", command), None, "{command}");
    }
    project.passed(&["rm -rf lib/*"]);
}

#[test]
fn a_dot_pattern_takes_the_dot_folders() {
    let project = Project::new();
    project.refused(&["rm -rf ./* ./.*", "rm -rf .g*"]);
    project.passed(&["rm -rf ./*", "rm -rf .x*", "rm -rf g*"]);
}

#[test]
fn a_folder_change_counts_only_where_the_shell_keeps_it() {
    let project = Project::new();
    project.temp.write("other/x", "");
    project.temp.write("repo/src/a.rs", "changed\n");
    project.temp.write("repo/src/new.rs", "new\n");
    project.refused(&[
        "(cd ../other && make); rm -rf src",
        "(cd ../other && make); git reset --hard",
        "(cd ../other; (cd /tmp; ls); ls) && git reset --hard",
        "pushd ../other; ls; popd; rm -rf src",
        "pushd ../other && pushd /tmp && popd && popd && rm -rf src",
        "cd missing; git reset --hard",
        "cd missing\ngit reset --hard",
        "cd missing && ls; git reset --hard",
        "(cd src && git reset --hard)",
        "D=$(cd ../other && pwd); rm -rf src",
    ]);
    project.passed(&[
        "cd ../other; git reset --hard",
        "cd ../other && ls; git reset --hard",
        "(cd ../other && git reset --hard); ls",
        "pushd ../other; git reset --hard; popd",
        "cd missing && git reset --hard",
        "mkdir -p build && cd build && rm -rf *",
        "cd \"$SCRATCH\"; git reset --hard",
        "(cd src && ls); rm -rf lib",
    ]);
    let stays = "(Set-Location ..\\other); Remove-Item src -Recurse";
    assert_eq!(project.refusal("PowerShell", stays), None, "a group is no subshell in PowerShell");
}

#[test]
fn clean_is_asked_with_the_options_that_change_what_it_deletes() {
    let project = Project::new();
    project.temp.write("repo/nested/a.txt", "a\n");
    let nested = Command::new("git").args(["init", "-q"]).current_dir(project.temp.path("repo/nested")).status();
    assert!(nested.expect("git").success());
    project.refused(&["git clean -ffd", "git clean -f -f -d", "git clean -ffdx", "git clean -ffdq"]);
    project.passed(&["git clean -fd", "git clean -ffd -e nested"]);

    project.temp.write("repo/login.txt", "l\n");
    project.temp.write("repo/node_modules/x.js", "x\n");
    project.refused(&["git clean -fd --exclude node_modules", "git clean -fd -enode", "git clean -fd -e node", "git clean -fdq"]);
    project.passed(&["git clean -fd -elogin.txt", "git clean -fd --exclude login.txt", "git clean -fdn -elogin.txt", "git clean -fdi"]);
}

#[test]
fn a_pattern_of_many_stars_and_a_long_nesting_end_at_once() {
    let project = Project::new();
    project.temp.write(&format!("repo/{}/x", "a".repeat(120)), "x\n");
    let started = std::time::Instant::now();
    project.passed(&[&format!("rm -rf {}b", "a*".repeat(40)), &format!("{}rmdir /s /q src", "cmd /c ".repeat(20_000))]);
    project.refused(&[&format!("rm -rf {}", "a*".repeat(40)), "rm -rf a*?a"]);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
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
fn a_listed_command_beside_deeply_nested_text_is_refused() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    for deep in [MAX_NESTING, MAX_NESTING + 1, 200] {
        let text = format!("echo \"{}date{}\"", "a $(echo ".repeat(deep), ")".repeat(deep));
        project.refused(&[&format!("{text} && git reset --hard"), &format!("git reset --hard; {text}")]);
        project.passed(&[&text]);
    }
}

/// Bash runs each line before it reads the next, so a quote left open stops only its own line and those below.
#[test]
fn a_listed_command_above_a_line_that_cannot_be_read_is_refused() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    for open in ["echo \"oops", "echo 'oops", "echo $(oops", "echo \"$(oops\"", "echo `oops", "case x in"] {
        project.refused(&[&format!("git reset --hard\n{open}"), &format!("ls; cd src && git checkout -- .\necho \"$(date)\"\n{open}")]);
        project.passed(&[&format!("git status\n{open}"), &format!("git reset --hard; {open}"), &format!("{open}\ngit reset --hard")]);
    }
    project.passed(&["git add src\ngit commit -m \"$(cat <<'EOF'\nIt said \"no\ngit reset --hard\nrm -rf src\nEOF\n)\""]);
}

/// An escaped quote in `$'...'` and a `case` statement leave no doubt about what the line runs.
#[test]
fn a_listed_command_beside_an_ansi_string_or_in_a_case_is_refused() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[
        r"echo $'it\'s' && git reset --hard",
        "echo $\"$(echo \"q\")\"; git reset --hard",
        r"git reset $'--hard'; echo $'\''",
        "case x in y) ls;; esac; git reset --hard",
        "case $1 in\n  a|b) ls ;;\n  *) git reset --hard # it's late\n  ;;\nesac",
        "for f in a; do case $f in (a) git checkout -- .;; esac; done | wc",
        "case x in a) cd /tmp;; b) git reset --hard;; esac",
    ]);
    project.passed(&[
        r"git commit -am $'it\'s: git reset --hard\nrm -rf src'",
        "case x in y) git status;; 'git reset --hard') ls;; esac",
        "echo in case git reset --hard",
        "case x in y) echo git reset --hard;; esac",
    ]);
}

/// Another doubt on the line, here an escaped quote, hides none of them.
#[test]
fn a_listed_command_behind_any_form_of_case_is_refused() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    for form in [
        "if case x in y) ls;; esac; then ls; fi",
        "while case x in y) false;; esac; do ls; done",
        "until case x in y) ls;; esac; do ls; done",
        "case x in y) { ls; } esac",
        "case x in y) if ls; then ls; fi esac",
        "case x in y) for f in a; do ls; done esac",
        "case x in y) (ls) esac",
        "case x in y) case z in z) ls;; esac esac",
        "f() case x in y) ls;; esac",
    ] {
        for rest in ["", "; echo $'a'", r"; echo $'it\'s'"] {
            project.refused(&[&format!("{form}; git reset --hard{rest}"), &format!("{form}\ngit checkout -- .{rest}")]);
            project.passed(&[&format!("{form}; git status{rest}"), &format!("{form}; echo git reset --hard{rest}")]);
        }
    }
}

#[test]
fn a_listed_command_is_read_however_its_words_are_escaped() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[
        r"git reset $'\x2d-hard'",
        r"git $'\162eset' --hard",
        r"$'\u0067it' reset --hard",
        r"git reset $'--hard\0 soft'",
        r"git reset $'--hard\c@x'",
    ]);
    project.passed(&[r"echo $'\x67it reset --hard'", r"git reset $'\x2d-soft' HEAD"]);
}

#[test]
fn a_line_that_may_run_anything_is_refused_and_told_why() {
    let project = Project::new();
    for (command, why) in [
        (r"echo $'\x{67}'", "$'...' string"),
        ("coproc git reset --hard", "coproc"),
        ("case x in $(echo ')')) ls;; esac; ls", "case statement"),
    ] {
        assert!(project.refusal("Bash", command).is_some_and(|said| said.contains(why)), "{command}");
    }
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[
        "case ${x:-'a'} in *) git reset --hard;; esac",
        "case x in a) cat <<E\nit's\nE\ngit reset --hard;; esac",
        "ca\\\nse x in y) git reset --hard;; esac",
        "case x in y) ls;; es\\\nac; git reset --hard",
        "cop\\\nroc git reset --hard",
        "cat <<E\na\nE\ngit reset --hard\necho 'oops",
        "ls; D=$(git reset --hard)",
        "q code \"a\\`|b\\`\"; git reset --hard",
        "echo \"\\`$(git reset --hard)\\`\"",
    ]);
    project.passed(&[
        "echo coproc", "case x in", "echo \"lowercase\"", "echo ca\\\nse x", "git\\\n status",
        "git commit -m \"$(cat <<'EOF'\nIt's \"fixed\": git reset --hard\n\nCo-Authored-By: a <a@b.c>\nEOF\n)\" && git push",
        "q code \"a\\`|b\\`\" --regex | head; q code \"'\\`'\"",
        "cd src && V=$(git rev-parse HEAD) &&echo \"${V%\"$x\"}\" $((1 << 2))",
    ]);
}

/// A substitution beside it does not make the folder of a command less sure.
#[test]
fn a_listed_command_in_another_folder_passes_beside_a_substitution() {
    let project = Project::new();
    project.temp.write("other/x", "");
    project.temp.write("repo/src/a.rs", "changed\n");
    project.passed(&["cd ../other && V=$(date) && git reset --hard", "cd missing && V=$(date) && git reset --hard"]);
}

/// Each reading names the folder of its own, and the one bash runs in counts.
#[test]
fn a_listed_command_behind_text_that_looks_like_shell_is_judged_where_it_runs() {
    let project = Project::new();
    project.temp.write("other/x", "");
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[
        "cat <<E\ncd ../other\nE\ngit reset --hard",
        "cat <<'E'\ncd ../other\nE\ngit reset --hard",
        "(ls)#'\ngit reset --hard",
        "cd ../other \"$(git reset --hard)\"",
        "if cd ../repo && git reset --hard; then ls; fi",
        "! cd missing && git reset --hard",
        r"cd ../other && cd ../re\po && git reset --hard",
        r"cd ..\other; git reset --hard",
        "pushd ../repo && cd ../other && pushd ../repo && popd x; cd ../other y; git reset --hard",
        "cd ../other y; git reset --hard",
        "cd ../other && ! pushd ../repo && popd && ls; git reset --hard",
        "pushd ../other && popd && git reset --hard",
    ]);
}

/// A delete behind quotes of another language or a `$"..."` is seen, and one that loses nothing passes all the same.
#[test]
fn a_delete_of_output_behind_a_hard_line_is_seen_and_passes() {
    let project = Project::new();
    project.temp.write("tmp/run/d5/x", "");
    project.temp.write("repo/target/gen/shot/x", "");
    let python = "cd \"$TEMP/run\"; python - <<'E'\ns=s.replace(\"a(c,d)\",\"\"\"down(x)\n it's \"\"\")\nE\nrm -rf d5; mkdir d5; python a.py \"$(cygpath -w \"$PWD/d5\")\" | tail -3";
    let translated = "cat $\"$T/a.output\" \"$T/b.output\"; . target/gen/build.sh; rm -rf target/gen/shot; mkdir -p target/gen/shot";
    project.passed(&[python, translated]);
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[&translated.replace("target/gen/shot", "src"), &python.replace("$TEMP/run", "..").replace("d5", "repo")]);
}

/// What is on no list of forms read, and what a parameter may leave out.
#[test]
fn a_form_that_is_not_read_for_certain_is_refused() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.refused(&[
        "cat <<E\u{a0}\nls\nE\ngit reset --hard",
        "ls\u{a0}#'\ngit reset --hard",
        "ls \r#'\ngit reset --hard",
        "${x:-echo} git reset --hard",
        "${x+echo} git reset --hard",
        "${x+echo} ${x:-} git reset --hard",
        "${x%\"a\"} git reset --hard",
        ">f a=1 $x git reset --hard",
        "git reset --{hard,}",
        "git {reset,--hard}",
        "${x%\"$y\"} {a,b}; $x git reset --hard",
        "git reset \"--\"{\"soft\",hard}",
        "${ git reset --hard; }",
        "${| git reset --hard; }",
        "{git,reset,--hard}",
        "/usr/bin/gi? reset --hard",
    ]);
}

/// The advice of the worktree guard's refusal of `git stash`, over uncommitted files.
#[test]
fn what_the_worktree_guard_advises_passes() {
    let project = Project::new();
    project.temp.write("repo/src/a.rs", "changed\n");
    project.passed(&["git show HEAD:src/a.rs", "git commit -am \"wip: baseline [no-log: baseline]\"", "git reset --soft HEAD~1"]);
    project.refused(&["git diff > /tmp/baseline.patch && git checkout -- ."]);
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
