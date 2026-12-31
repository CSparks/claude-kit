//! A shell command that rewrites sources waits for a build as an edit does (KIT-T2506).

mod support;

use std::thread;
use std::time::{Duration, Instant};

use hook_holder_beat::stopped::note_stopped;
use hook_shell_writes::{CHECK, HOLD};
use kit_broker::slots::admitted_edit::marks_in;
use kit_broker::slots::write_window::{blocking_windows, Place};
use kit_build::log_entries::Entries;
use kit_build::log_text;
use support::{Game, HELD, LONG_MS};

#[test]
fn a_pull_during_a_build_waits_and_runs_after_it() {
    let game = Game::new();
    game.build_starts();
    let call = game.call("PreToolUse", "git pull", "pull-1", LONG_MS);
    let answer = thread::scope(|scope| {
        let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
        game.until_logged("start");
        thread::sleep(HELD);
        assert!(!waiting.is_finished(), "the build still compiles the tree");
        assert!(game.marked().is_empty(), "a command that waits has no mark, so no build waits for it");
        game.build_ends();
        waiting.join().unwrap()
    });
    assert_eq!((answer.refusal, answer.faults), (None, Vec::new()));
    assert_eq!(game.events(), ["shell start ", "shell end ran after the wait"]);
    let (repo, later) = (game.repo(), kit_base::Clock::system().now_ms);
    let crate_dir = format!("{repo}/crates/a");
    let waits_for = marks_in(&[&crate_dir], later, Place { cwd: &repo, env: &call.env }).unwrap();
    assert_eq!(waits_for.len(), 1, "a build of a crate of the repo that asks now waits for the pull");
    assert!(u128::from(HOLD.waited_ms(&call)) >= HELD.as_millis());
    assert_eq!(call.env.starts() + call.env.shared_starts(), 0, "no program is started");
    HOLD.run(&game.call("PostToolUse", "git pull", "pull-1", LONG_MS)).unwrap();
    assert!(game.marked().is_empty(), "the mark goes with the call");
}

#[test]
fn a_removal_after_a_refused_edit_of_the_crate_is_refused_too() {
    let game = Game::new();
    let run = |command: &str| HOLD.run(&game.call("PreToolUse", command, "d-1", LONG_MS)).unwrap().refusal.unwrap_or_default();
    assert_eq!(run("rm crates/a/src/old.rs"), "", "nothing was refused");
    let call = game.call("PreToolUse", "true", "d-1", LONG_MS);
    let writer = kit_store::tool_writes::writer_id(call.payload.session_id(), &call.agent());
    // Under the folder as the call names it: a test folder has a short and a long spelling.
    let (refused, scope) = (format!("{}/crates/a/src/lib.rs", call.work_dir()), [format!("{}/crates/a", call.work_dir())]);
    kit_broker::builds::batch_refusal::note_batch_refusal(&refused, &writer, &scope, "e", call.clock.now_ms, &call.env).unwrap();
    for command in ["rm crates/a/src/old.rs", "git rm -q crates/a/src/old.rs", "git mv crates/a/src/old.rs crates/a/src/new.rs"] {
        assert!(run(command).contains("is not removed either"), "{command}");
    }
    assert_eq!(run("rm notes.txt"), "", "a file no build reads");
    assert_eq!(run("ls crates/a/src/old.rs"), "");
}

/// The two calls an agent sent together: the restore was refused, and the delete left the crate without its module.
#[test]
fn a_source_file_stays_while_a_mod_line_names_it() {
    let game = Game::new();
    let write = |file: &str, text: &str| game.repo_files.write(&format!("crates/a/src/{file}"), text);
    write("lib.rs", "mod speed;\nmod stage;\n#[cfg(wip_a)]\nmod later;\n");
    for file in ["speed.rs", "stage/mod.rs", "later.rs", "loose.rs"] {
        write(file, "");
    }
    let run = |command: &str| {
        let call = game.call("PreToolUse", command, "d-1", LONG_MS);
        let refused = HOLD.run(&call).unwrap().refusal.unwrap_or_default();
        assert_eq!(call.env.starts() + call.env.shared_starts(), 0, "no program is started");
        refused
    };
    for command in [
        "rm crates/a/src/speed.rs",
        "rm -f crates/a/src/loose.rs crates/a/src/speed.rs",
        "cd crates/a && rm src/speed.rs",
        "git rm -q crates/a/src/speed.rs",
        "rm -r crates/a/src/stage",
        "rm crates/a/src/stage/mod.rs",
    ] {
        let refused = run(command);
        assert!(refused.contains("still names it") && refused.contains("git stash push -u"), "{command}: {refused}");
    }
    for command in ["rm crates/a/src/loose.rs", "rm crates/a/src/later.rs", "rm -r crates/a", "git mv crates/a/src/speed.rs crates/a/src/speed/mod.rs", "git rm --cached crates/a/src/speed.rs"] {
        assert_eq!(run(command), "", "{command}");
    }
    write("lib.rs", "mod stage;\n");
    assert_eq!(run("rm crates/a/src/speed.rs"), "", "the line went first");
}

#[test]
fn a_failed_or_refused_call_drops_its_mark() {
    let game = Game::new();
    HOLD.run(&game.call("PreToolUse", "git merge x", "m-1", LONG_MS)).unwrap();
    HOLD.run(&game.call("PostToolUseFailure", "git merge x", "m-1", LONG_MS)).unwrap();
    assert!(game.marked().is_empty());
    HOLD.run(&game.call("PreToolUse", "git stash pop", "s-1", LONG_MS)).unwrap();
    HOLD.call_refused(&game.call("PreToolUse", "git stash pop", "s-1", LONG_MS));
    assert!(game.marked().is_empty());
}

#[test]
fn commands_that_change_no_work_tree_file_never_wait() {
    let game = Game::new();
    game.build_starts();
    let commands = [
        "git add -A", "git commit -m x", "git push", "git fetch", "git status", "git log -1", "git stash list", "git reset HEAD a",
        "git submodule status", "git apply --check p.patch", "git worktree list", "git checkout -b other", "git rm --cached a",
        "git restore --staged a", "git clean -n", "cargo fmt --check", "cargo build", "rustfmt --check src/lib.rs", "ls",
    ];
    for command in commands {
        let started = Instant::now();
        let answer = HOLD.run(&game.call("PreToolUse", command, "r-1", LONG_MS)).unwrap();
        assert_eq!(answer.refusal, None, "{command}");
        assert!(started.elapsed() < HELD, "{command}");
    }
    assert!(game.events().is_empty() && game.marked().is_empty());
}

#[test]
fn every_rewriting_command_is_held() {
    let game = Game::new();
    game.build_starts();
    let commands = [
        "git pull --rebase", "git merge main", "git rebase main", "git checkout other", "git switch other", "git restore src/lib.rs",
        "git reset --hard", "git stash", "git stash push -m x", "git submodule update --init", "git apply p.patch", "git am p.patch",
        "git cherry-pick abc", "git revert abc", "git clean -fd", "git mv a b", "git -C . pull", "cd . && git pull", "cargo fmt",
        "cargo fix", "cargo clippy --fix", "cargo add serde", "cargo update", "rustfmt src/lib.rs", "move-lines a b", "bash -c 'git pull'",
    ];
    for command in commands {
        let text = HOLD.run(&game.call("PreToolUse", command, "h-1", 0)).unwrap().refusal;
        let text = text.unwrap_or_else(|| panic!("{command} is not held"));
        assert_eq!(text.lines().count(), 1, "{text}");
        assert_eq!(text.contains("with Edit and Write"), command.ends_with("p.patch"), "only a patch goes another way: {text}");
    }
    assert!(game.marked().is_empty());
}

#[test]
fn a_build_in_another_repo_does_not_hold_the_pull() {
    let game = Game::new();
    let other = Game::new();
    game.hold(&[&other.repo()]);
    assert_eq!(HOLD.run(&game.call("PreToolUse", "git pull", "o-1", 0)).unwrap().refusal, None);
    assert!(game.events().is_empty());
}

#[test]
fn a_submodules_build_holds_a_submodule_update_and_not_a_plain_pull() {
    let game = Game::new();
    game.submodule("framework");
    game.hold(&[&format!("{}/framework/crates/a", game.repo())]);
    assert_eq!(HOLD.run(&game.call("PreToolUse", "git pull", "p-1", 0)).unwrap().refusal, None);
    for command in ["git submodule update", "git pull --recurse-submodules", "cd framework && git pull"] {
        assert!(HOLD.run(&game.call("PreToolUse", command, "p-2", 0)).unwrap().refusal.is_some(), "{command}");
    }
}

#[test]
fn a_line_that_builds_after_the_pull_waits_and_leaves_no_mark_for_its_own_build() {
    let game = Game::new();
    game.build_starts();
    let call = game.call("PreToolUse", "git pull && cargo test -p game", "c-1", LONG_MS);
    thread::scope(|scope| {
        let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
        game.until_logged("start");
        game.build_ends();
        assert_eq!(waiting.join().unwrap().refusal, None);
    });
    assert!(game.marked().is_empty(), "its own build would wait for the mark");
    assert_eq!(game.events(), ["shell start ", "shell end ran after the wait, unmarked since the line may build"]);
}

#[test]
fn a_command_never_waits_on_a_build_that_waits_for_it() {
    let game = Game::new();
    game.build_starts();
    let call = game.call("PreToolUse", "git pull", "d-1", LONG_MS);
    let started = Instant::now();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
        game.until_logged("start");
        thread::sleep(HELD);
        let repo = game.repo();
        let env = &call.env;
        let at = Place { cwd: &repo, env };
        let later = kit_base::Clock::system().now_ms;
        let parked = blocking_windows(&[&repo], "o|x", later, later, at).unwrap();
        assert_eq!(parked.len(), 1, "a build that asks from now on waits for the pull, and holds nothing meanwhile");
        assert!(marks_in(&[&repo], later, at).unwrap().is_empty(), "a build that holds does not wait for it");
        game.queue_build_asked_later();
        game.build_ends();
        assert_eq!(waiting.join().unwrap().refusal, None);
    });
    assert!(started.elapsed() < Duration::from_millis(LONG_MS / 2), "it did not wait for the queued build");
}

#[test]
fn a_stopped_turn_ends_the_wait() {
    let game = Game::new();
    game.build_starts();
    let call = game.call("PreToolUse", "git pull", "stopped-shell-call", LONG_MS);
    let answer = thread::scope(|scope| {
        let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
        game.until_logged("start");
        note_stopped("stopped-shell-call");
        waiting.join().unwrap()
    });
    assert!(answer.refusal.expect("refused").contains("the turn was stopped"));
    assert_eq!(game.events(), ["shell start ", "shell end stopped"]);
    assert!(game.marked().is_empty());
}

#[test]
fn a_command_that_outlasts_the_wait_is_refused_in_one_line() {
    let game = Game::new();
    game.build_starts();
    let text = HOLD.run(&game.call("PreToolUse", "git pull", "cap-1", HELD.as_millis() as u64)).unwrap().refusal.expect("held");
    assert_eq!(text.lines().count(), 1, "{text}");
    for part in ["check-id checkout-holder", "`git pull` was not run", "cargo test -p game", "Run it again."] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(game.events(), ["shell start ", "shell end refused at the cap"]);
}

#[test]
fn a_script_beside_a_build_is_not_held_and_is_counted() {
    let game = Game::new();
    HOLD.run(&game.call("PreToolUse", "python gen.py", "u-0", LONG_MS)).unwrap();
    assert!(game.events().is_empty(), "no build, no line");
    game.build_starts();
    assert_eq!(HOLD.run(&game.call("PreToolUse", "python gen.py --token=hunter2", "u-1", LONG_MS)).unwrap().refusal, None);
    assert_eq!(game.events(), ["shell unheld "]);
    assert!(!game.log_text().contains("hunter2"));
}

#[test]
fn builds_log_says_the_wait_and_the_unheld_call_in_plain_words() {
    let game = Game::new();
    game.build_starts();
    HOLD.run(&game.call("PreToolUse", "git pull", "l-1", HELD.as_millis() as u64)).unwrap();
    HOLD.run(&game.call("PreToolUse", "python gen.py", "l-2", LONG_MS)).unwrap();
    let entries = Entries::read(&game.log_dir(), 0).unwrap();
    assert!(entries.unread.is_empty(), "{:?}", entries.unread);
    let said: Vec<String> = entries.all.iter().map(|entry| log_text::line(entry, |_| None)).collect();
    let said = said.join("\n");
    assert!(said.contains("agent a, command `git pull`: waited under 1 s for `cargo test -p game` of"), "{said}");
    assert!(said.contains("; refused at the cap"), "{said}");
    assert!(said.contains("`python` ran beside `cargo test -p game` of") && said.contains("not held, since what it writes cannot be told"), "{said}");
    let totals = log_text::totals(&entries.all.iter().collect::<Vec<_>>()).join("\n");
    assert!(totals.contains("1 shell command held or refused beside a build: 1 refused"), "{totals}");
    assert!(totals.contains("1 shell command of unknown writes ran beside a build, not held"), "{totals}");
}

/// The hold ends before the other checks start, so their listing of the tree holds what others wrote during the wait.
#[test]
fn what_others_write_during_the_wait_is_not_the_commands() {
    let game = Game::new();
    game.build_starts();
    let command = "git pull";
    let call = game.call("PreToolUse", command, "w-1", LONG_MS);
    thread::scope(|scope| {
        let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
        game.until_logged("start");
        thread::sleep(HELD);
        game.repo_files.write("theirs.rs", "fn theirs() {}\n");
        game.build_ends();
        waiting.join().unwrap();
    });
    assert!(HOLD.runs_first() && u64::from(HOLD.waited_ms(&call)) >= HELD.as_millis() as u64);
    CHECK.run(&game.call("PreToolUse", command, "w-1", LONG_MS)).unwrap();
    game.repo_files.write("pulled.rs", "fn pulled() {}\n");
    CHECK.run(&game.call("PostToolUse", command, "w-1", LONG_MS)).unwrap();
    assert_eq!(game.credited(), ["pulled.rs"]);
}

#[test]
fn a_command_that_can_discard_work_is_sent_again_after_a_wait() {
    let game = Game::new();
    for command in ["git checkout -- a.rs", "git restore a.rs", "git stash", "git reset --hard", "git clean -fd", "git merge --abort"] {
        game.build_starts();
        let call = game.call("PreToolUse", command, command, LONG_MS);
        let text = thread::scope(|scope| {
            let waiting = scope.spawn(|| HOLD.run(&call).unwrap());
            thread::sleep(HELD);
            game.build_ends();
            waiting.join().unwrap().refusal.unwrap_or_else(|| panic!("{command} ran on the heels of the wait"))
        });
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("the build has ended; run it again"), "{text}");
        assert!(game.marked().is_empty());
        assert_eq!(HOLD.run(&game.call("PreToolUse", command, "again", LONG_MS)).unwrap().refusal, None, "{command}");
        HOLD.run(&game.call("PostToolUse", command, "again", LONG_MS)).unwrap();
    }
}

#[test]
fn a_powershell_line_is_held_like_a_bash_one() {
    let game = Game::new();
    game.build_starts();
    for command in ["git pull", "Set-Location .; git pull", "cargo fmt"] {
        let answer = HOLD.run(&game.call_of("PowerShell", "PreToolUse", command, "ps-1", 0)).unwrap();
        assert!(answer.refusal.is_some(), "{command}");
    }
}

/// Prints what the check adds to a call; run with `--nocapture` to read it.
#[test]
fn an_ordinary_call_costs_next_to_nothing() {
    let game = Game::new();
    for command in ["ls -la", "git status --short", "cargo build", "git pull"] {
        let calls: Vec<_> = (0..200).map(|n| game.call("PreToolUse", command, &format!("t-{n}"), LONG_MS)).collect();
        let started = Instant::now();
        for call in &calls {
            HOLD.run(call).unwrap();
        }
        let each = started.elapsed().as_secs_f64() * 1000.0 / 200.0;
        println!("shell-hold, no build, `{command}`: {each:.3} ms a call");
        assert!(each < 100.0, "{command}: {each} ms");
    }
}
