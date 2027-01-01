//! Every listed command inside every construct the line reader knows, two deep: each is found or its line refused. The
//! commands are data and are never run.

use std::collections::BTreeSet;

use hook_core::testing::{TempDir, TestCall};
use hook_destructive_gate::list::{listed, LIST};
use hook_destructive_gate::CHECK;
use kit_base::Env;
use serde_json::json;

const DENIED: [&str; 7] =
    ["git reset --hard", "git clean -fd", "git checkout -- .", "git restore src", "git stash drop", "git push --force", "rm -rf src"];

type Construct = (&'static str, fn(&str) -> String);

const CONSTRUCTS: [Construct; 21] = [
    ("case", |c| format!("case x in\n  a) {c}\n  ;;\nesac")),
    ("case on one line", |c| format!("case ${{x:-'a'}} in *) {c};; esac")),
    ("case word", |c| format!("case $({c}\n) in a) ls;; esac")),
    ("if", |c| format!("if {c}\nthen ls; fi")),
    ("then", |c| format!("if ls; then {c}\nfi")),
    ("while", |c| format!("while {c}\ndo ls; done")),
    ("until", |c| format!("until {c}\ndo ls; done")),
    ("for", |c| format!("for f in a; do {c}\ndone")),
    ("braces", |c| format!("{{ {c}\n}}")),
    ("group", |c| format!("( {c}\n)")),
    ("function", |c| format!("f() {{\n{c}\n}}; f")),
    ("substitution", |c| format!("x=$( {c}\n)")),
    ("quoted substitution", |c| format!("echo \"it's $( {c}\n)\"")),
    ("backticks", |c| format!("echo `{}`", c.replace('\\', "\\\\").replace('`', "\\`"))),
    ("behind a heredoc", |c| format!("cat <<E\nit's\nE\n{c}")),
    ("behind a literal heredoc", |c| format!("cat <<'E'\nit's $(\nE\n{c}")),
    ("in a heredoc", |c| format!("cat <<E\nit's $( {c}\n)\nE")),
    ("arm with a heredoc", |c| format!("case x in\n  a) cat <<E\nit's\nE\n  {c}\n  ;;\nesac")),
    ("behind a dollar quote", |c| format!("echo $'it\\'s \\x27'; {c}")),
    ("in a parameter", |c| format!("echo \"${{x:-$( {c}\n)}}\"")),
    ("behind a parameter", |c| format!("echo \"${{x%\"$y\"}}\" ${{z:-'a'}}; {c}")),
];

struct Folder {
    temp: TempDir,
    env: Env,
}

impl Folder {
    fn new() -> Folder {
        let temp = TempDir::new("destructive-wrapped");
        temp.write("repo/.ai/config.yml", "x\n");
        temp.write("repo/src/a.rs", "a\n");
        Folder { temp, env: Env::from_process() }
    }

    fn names(&self, command: &str) -> Vec<&'static str> {
        listed(command, "Bash", &self.temp.path("repo"), &self.env).into_iter().map(|found| found.entry.name).collect()
    }

    fn refusal(&self, command: &str) -> Option<String> {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } });
        TestCall::new(payload).cwd(&self.temp.path("repo")).run(CHECK).expect("a verdict").refusal
    }
}

#[test]
fn a_listed_command_two_constructs_deep_is_found_or_its_line_refused() {
    let folder = Folder::new();
    let plain: BTreeSet<&str> = DENIED.iter().flat_map(|command| folder.names(command)).collect();
    assert_eq!(plain, LIST.iter().map(|entry| entry.name).collect(), "one command for each entry of the list");

    let mut missed = Vec::new();
    for command in DENIED {
        let name = folder.names(command)[0];
        for (outer, around) in CONSTRUCTS {
            for (inner, inside) in CONSTRUCTS {
                let line = around(&inside(command));
                if !folder.names(&line).contains(&name) && folder.refusal(&line).is_none() {
                    missed.push(format!("{command}: {inner} in {outer}"));
                }
            }
        }
    }
    assert!(missed.is_empty(), "{} missed:\n{}", missed.len(), missed.join("\n"));
}

#[test]
fn a_command_that_loses_nothing_passes_in_each_construct() {
    let folder = Folder::new();
    for (name, around) in CONSTRUCTS {
        for command in ["git status", "echo git reset --hard", "git commit -m 'rm -rf src'"] {
            assert_eq!(folder.refusal(&around(command)), None, "{name}: {command}");
        }
    }
}

/// The folder is read past the same words as the command.
#[test]
fn a_folder_change_in_a_group_behind_a_keyword_moves_the_commands_after_it() {
    let folder = Folder::new();
    folder.temp.write("repo/inner/a.rs", "a\n");
    for line in ["if { cd inner; git reset --hard; }; then ls; fi", "if ls; then { cd inner && git reset --hard; }; fi"] {
        let found = listed(line, "Bash", &folder.temp.path("repo"), &folder.env);
        let inner = found.iter().any(|found| found.dir.as_deref().is_some_and(|dir| dir.ends_with("inner")));
        assert!(inner, "{line}");
    }
}

/// A text a parameter gives unquoted is split into the words of a command.
#[test]
fn a_listed_command_given_by_a_parameter_is_found() {
    let folder = Folder::new();
    for command in DENIED {
        let name = folder.names(command)[0];
        for line in [format!("${{x:-{command}}}"), format!("ls; ${{x:={command}}}"), format!("x=1 ${{y:+{command}}}")] {
            assert!(folder.names(&line).contains(&name), "{line}");
        }
    }
    assert!(folder.names("git reset ${mode:---hard}").contains(&"git reset --hard"));
    assert_eq!(folder.names("echo \"${x:-git reset --hard}\""), Vec::<&str>::new());
}
