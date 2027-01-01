//! A line that names a file release or an agent's release in quoted text is refused like a call of it, and told to word it
//! differently: what a line runs cannot be told from its quotes (KIT-T2690).

use hook_claims_release_gate::CHECK;
use hook_parity::{run_rust, Side};
use serde_json::json;

fn answer(side: &Side, tool: &str, command: &str, agent: &str) -> (i32, String) {
    let mut payload = json!({ "session_id": "mention", "cwd": side.repo, "hook_event_name": "PreToolUse",
        "tool_name": tool, "tool_input": { "command": command } });
    if !agent.is_empty() {
        payload["agent_id"] = json!(agent);
    }
    let answer = run_rust(CHECK, &payload, side);
    (answer.status, answer.stderr)
}

#[test]
fn a_note_that_mentions_it_is_told_to_word_it_differently() {
    let side = Side::new("mention");
    for command in [
        "gate-strictness mark claims-release stopped \"a note (KIT-T1) that says claims --done runs alone\"",
        "gate-strictness mark claims-release stopped \"a note (KIT-T1) that says claims --release is refused\"",
        "cap bug \"claims --done a.rs (refused)\" --project claude-kit",
        "git commit -m \"claims --done a.rs (x)\"",
    ] {
        let (status, said) = answer(&side, "Bash", command, "subAgent1");
        assert!(status == 2 && said.contains("word it differently"), "{command}: {said}");
    }
    let (status, said) = answer(&side, "Bash", "gate-strictness mark claims-release stopped \"a note that says the file release runs alone\"", "subAgent1");
    assert_eq!(status, 0, "{said}");
}

/// Each line with the flag of the file release and with that of an agent's.
#[test]
fn a_real_call_is_refused_however_it_is_hidden() {
    let side = Side::new("mention-real");
    for (tool, command) in [
        ("Bash", "gate-strictness mark x stopped \"claims --done a.rs\"; claims --done a.rs"),
        ("Bash", "claims --done a.rs && gate-strictness mark x stopped \"claims --done a.rs\""),
        ("Bash", "'claims' '--done' a.rs; git status"),
        ("Bash", "gate-strictness mark x stopped \"$(claims --done a.rs)\""),
        ("Bash", "gate-strictness mark x stopped \"`claims --done a.rs`\""),
        ("Bash", "bash -c \"claims --done a.rs\"; git status"),
        ("Bash", "/usr/bin/bash.exe -c \"claims --done a.rs\""),
        ("Bash", "ssh here \"claims --done a.rs\""),
        ("Bash", "git log --format='claims --done a.rs' | bash"),
        ("Bash", "git log --format 'claims --done a.rs' |& bash"),
        ("Bash", "git log --format 'claims --done a.rs' | head -1 | sh"),
        ("Bash", "git log --format 'claims --done a.rs' | tee x.sh; sh x.sh"),
        ("Bash", "git log --format 'claims --done a.rs' > x.sh; sh x.sh"),
        ("Bash", "git log --format 'claims --done a.rs' | head -1 > x.sh; sh x.sh"),
        ("Bash", "X='claims --done a.rs'; $X"),
        ("Bash", "find . -name a.rs -exec claims --done {} +"),
        ("Bash", "git status & claims --done a.rs"),
        ("Bash", "gate-strictness mark x stopped \"claims --done a.rs"),
        ("PowerShell", "gate-strictness mark x stopped (claims --done a.rs)"),
        ("PowerShell", "iex \"claims --done a.rs\""),
        // Reserved words and groups.
        ("Bash", "if true; then bash -c \"claims --done a.rs\"; fi"),
        ("Bash", "! bash -c \"claims --done a.rs\""),
        ("Bash", "if true; then echo \"claims --done a.rs\"; fi | bash"),
        ("Bash", "{ echo \"claims --done a.rs\"; } | bash"),
        ("Bash", "(echo \"claims --done a.rs\"; echo x) | bash"),
        ("Bash", "for x in a; do echo \"claims --done a.rs\"; done | sh"),
        // A program that is quoted, given by its path, or not known to only store its arguments.
        ("Bash", "\"/c/Program Files/Git/bin/bash.exe\" -c \"claims --done a.rs\""),
        ("Bash", "'/c/my tools/run' echo \"claims --done a.rs\""),
        ("Bash", "\"echo\" \"claims --done a.rs (x)\""),
        ("Bash", "./gate-strictness mark x stopped \"claims --done a.rs\""),
        ("Bash", "busybox sh -c \"claims --done a.rs\""),
        ("Bash", "gh issue comment 4 --body \"claims --done a.rs\""),
        // Options that run what they are given, and one that sets what a later command runs.
        ("Bash", "git -c alias.x=\"!claims --done a.rs\" x"),
        ("Bash", "git -c \"alias.x=!claims --done a.rs\" commit -m x"),
        ("Bash", "git rebase --exec \"claims --done a.rs (x)\""),
        ("Bash", "git commit --template \"claims --done a.rs (x)\""),
        ("Bash", "printf -v GIT_EDITOR \"claims --done a.rs (x)\"; git commit"),
        ("Bash", "printf -v GIT_EDITOR \"claims --done a.rs\"; git commit"),
        ("Bash", "printf '-v' GIT_EDITOR \"claims --done a.rs\"; git commit"),
        ("Bash", "printf \"-vGIT_EDITOR\" 'claims --done a.rs'; git commit"),
        ("Bash", "rem \"claims --done a.rs (x)\""),
        // A control character may end a command, also where a redirect is taken out or a comment is blanked.
        ("PowerShell", "echo x\rclaims --done a.rs"),
        ("PowerShell", "echo \"claims --done (x)\"\rclaims --done a.rs"),
        ("PowerShell", "echo \"claims --done (x)\" \u{85}claims --done a.rs"),
        ("PowerShell", "echo x 2>&1\rclaims --done a.rs"),
        ("PowerShell", "echo x > /dev/null\rclaims --done a.rs"),
        ("PowerShell", "echo x # note\rclaims --done a.rs"),
        ("PowerShell", "echo x <# note\rclaims #> --done a.rs"),
        ("Bash", "echo \"claims --done x\" 2>&1\u{b}; true"),
        ("Bash", "echo \"claims --done (x)\"\nsh x.sh"),
        // Pipes, substitutions and what a later command could run.
        ("Bash", "gate-strictness mark x stopped \"claims --done (a)\" | tail -3"),
        ("Bash", "echo \"claims --done (a)\" | cat; true | bash"),
        ("Bash", "echo \"claims --done (a)\" || bash"),
        ("Bash", "alias echo=eval; echo \"claims --done a.rs (x)\""),
        ("Bash", "printf -v X \"claims --done a.rs (x)\"; $X"),
        ("Bash", "echo 'a '\"$(claims --done a.rs)\"' b'"),
        ("PowerShell", "echo \"a\u{201d}; claims --done a.rs; echo \u{201c}b c\""),
    ] {
        assert_eq!(answer(&side, tool, command, "").0, 2, "main thread, {tool}: {command:?}");
        for flag in ["--done", "--release"] {
            let command = command.replace("--done", flag);
            assert_eq!(answer(&side, tool, &command, "subAgent1").0, 2, "{tool}: {command:?}");
        }
    }
}

#[test]
fn a_script_that_starts_a_hook_is_found_beside_an_ansi_string_and_in_a_case() {
    let side = Side::new("mention-script");
    side.write("repo/target/probe/spawns.mjs", "import { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs'], { input: '{}' });\n");
    side.write("repo/target/probe/plain.mjs", "console.log(1);\n");
    for command in [r"echo $'it\'s' && node target/probe/spawns.mjs", "case x in y) ls;; *) node target/probe/spawns.mjs;; esac", "while case x in y) ls;; esac; do ls; done; node target/probe/spawns.mjs; echo $'a'", r"echo $'\x{61}'; node target/probe/spawns.mjs", r"$'\x6eode' target/probe/spawns.mjs"] {
        assert_eq!(answer(&side, "Bash", command, "subAgent1").0, 2, "{command}");
        assert_eq!(answer(&side, "Bash", &command.replace("spawns", "plain"), "subAgent1").0, 0, "{command}");
    }
}

#[test]
fn a_hook_entry_is_read_however_its_name_is_escaped_and_named_where_a_line_is_in_doubt() {
    let side = Side::new("mention-escaped");
    for command in [r"node $'hooks/fl\x75sh.mjs'", r"$'\x6eode' $'hooks/flush.\155js'", "coproc node hooks/flush.mjs"] {
        assert_eq!(answer(&side, "Bash", command, "subAgent1").0, 2, "{command}");
    }
    assert_eq!(answer(&side, "Bash", "bash <<'E'\ncoproc node hooks/flush.mjs\nE", "subAgent1").0, 2, "a text bash runs");
    assert_eq!(answer(&side, "Bash", r"node $'tools/b\x75ild.mjs'", "subAgent1").0, 0);
    let names_hooks = "cat > target/list.mjs <<'E'\nconsole.log('see hooks/flush.mjs', `it's (${one})`);\nE\nls";
    assert_eq!(answer(&side, "Bash", names_hooks, "subAgent1").0, 0, "a script that only names one");
    for command in [
        "bin/t notes KIT-T1 'The tests (uncommitted in hooks/flush.mjs) end; only hooks/lib/a.mjs(b) is left.'; git status -sb | head -1",
        "node -e '\nconst r=(a,b)=>{if(!a)throw Error(\"no: \"+a)};\nr(\"[paths: hooks/flush.mjs, hooks/lib/a.mjs]\",\"the hook\\u0027s `x\")' a",
    ] {
        assert_eq!(answer(&side, "Bash", command, "subAgent1").0, 0, "an argument that only names one: {command}");
    }
    assert_eq!(answer(&side, "Bash", "bash -c 'coproc node hooks/flush.mjs'", "subAgent1").0, 2, "an argument a shell runs");
}

#[test]
fn a_control_character_beside_a_hook_entry_or_a_release_is_refused_unparsed() {
    let side = Side::new("mention-entry");
    for command in [
        "node --title=\u{1}x hooks/flush.mjs",
        "echo x\rnode hooks/flush.mjs",
        "echo x 2>&1\rnode hooks/flush.mjs",
        "echo x # note\rnode hooks/flush.mjs",
        "echo x\r\n\rnode \"hooks/\"flush.mjs",
        "claims --done a.rs\u{1}",
        "echo \u{1b} \"cla\"ims --re'lease' a55dead0",
    ] {
        for (tool, agent) in [("Bash", ""), ("Bash", "subAgent1"), ("PowerShell", "subAgent1")] {
            let (status, said) = answer(&side, tool, command, agent);
            assert!(status == 2 && said.contains("control character"), "{tool} {agent}: {command:?}: {said}");
        }
    }
    assert_eq!(answer(&side, "Bash", "echo x\r\necho node hooks/flush.mjs", "").0, 2, "lines ended by a carriage return");
    for command in ["echo node hooks/flush.mjs", "node --title=\u{1}x tools/build.mjs"] {
        assert_eq!(answer(&side, "Bash", command, "").0, 0, "{command:?}");
    }
}

#[test]
fn each_of_the_two_checks_holds_where_the_other_is_excluded() {
    let both = "node --title=\u{1}x hooks/flush.mjs; claims --done a.rs";
    for (excluded, status) in [("claims-release", 2), ("hook-entry-run", 2), ("\"*\"", 0)] {
        let side = Side::new("mention-excluded");
        std::fs::write(format!("{}/.claude-kit-ignore.yaml", side.repo), format!("{excluded}:\n  - \"**\"\n")).expect("the exclusion");
        assert_eq!(answer(&side, "Bash", both, "").0, status, "without {excluded}");
    }
}
