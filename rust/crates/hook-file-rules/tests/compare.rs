//! The Rust against the JavaScript in one node run over the command strings of the gate tests. A difference is a
//! failure unless DIFFERENCES.md names it: the Rust refuses where the JavaScript passed, never the other way round.

use std::process::Command;

use hook_core::testing::TempDir;
use hook_file_rules::branch_ops::{classify_git_segment, tokenize, Lookups, Verdict};
use hook_file_rules::python_stdin::python_stdin_command;
use hook_file_rules::tree_delete::tree_delete_targets;
use kit_base::jspath::{resolve, Style};
use kit_base::Env;
use kit_shell::shell_segments::segments;
use regex::Regex;
use serde_json::Value;

const DIFFERENCES: &str = include_str!("../DIFFERENCES.md");

/// The texts DIFFERENCES.md lists for one kind of allowed difference.
fn listed_texts(kind: &str) -> Vec<&'static str> {
    let prefix = format!("- {kind}: `");
    let texts: Vec<&str> =
        DIFFERENCES.lines().filter_map(|line| line.trim_end().strip_prefix(&prefix)?.strip_suffix('`')).collect();
    assert!(!texts.is_empty(), "DIFFERENCES.md lists no {kind} text");
    texts
}

fn verdicts(command: &str, shell: &str, is_branch: bool) -> Vec<String> {
    let git = Regex::new(r"(?s)^(?:[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*git(?:\.exe)?\s+(.+)").unwrap();
    let lookups = Lookups {
        is_branch: &|_| is_branch,
        is_remote_only: &|_| false,
        is_default: &|name| name == "main" || name == "master",
    };
    segments(command, shell)
        .parts
        .iter()
        .filter_map(|part| git.captures(kit_base::jstext::trim(&part.text)))
        .map(|found| match classify_git_segment(&tokenize(&found[1], shell), &lookups) {
            Verdict::Allowed => String::new(),
            Verdict::Flip(op) => format!("flip {op}"),
            Verdict::Clone { src, dest } => format!("clone {src} {dest}"),
        })
        .collect()
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_rust_answers_as_the_javascript_does_or_stricter() {
    let temp = TempDir::new("file-rules-compare");
    temp.write("src/a.rs", "fn main() {}\n");
    temp.write("assets/tmp/x", "x");
    let fixture = resolve(Style::native(), &temp.path(""), &[]);
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/compare.mjs");
    let kit = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let kit = resolve(Style::native(), kit, &[]);
    let run = Command::new("node").args([script, &kit, &fixture]).output().expect("node runs");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let cases: Vec<Value> = serde_json::from_slice(&run.stdout).unwrap();
    assert!(cases.len() > 80, "only {} command strings were read", cases.len());

    let env = Env::from_process();
    let (stricter_git, stricter_delete) = (listed_texts("git"), listed_texts("delete"));
    let mut wrong = Vec::new();
    for case in &cases {
        let command = case["command"].as_str().unwrap();
        for row in case["shells"].as_array().unwrap() {
            let shell = row["shell"].as_str().unwrap();
            for (mode, is_branch) in [("none", false), ("branch", true)] {
                let (js, ours) = (strings(&row[mode]), verdicts(command, shell, is_branch));
                let stricter = js.len() == ours.len()
                    && js.iter().zip(&ours).all(|(a, b)| a == b || (a.is_empty() && stricter_git.iter().any(|s| command.contains(s))));
                if !stricter {
                    wrong.push(format!("branch {mode} {shell:?} {command:?}: js {js:?} rust {ours:?}"));
                }
            }
            let (js, ours) = (strings(&row["deletes"]), tree_delete_targets(command, &fixture, &fixture, shell, &env));
            let listed = stricter_delete.iter().any(|s| command.contains(s));
            if js != ours && !(listed && js.iter().all(|path| ours.contains(path))) {
                wrong.push(format!("delete {shell:?} {command:?}: js {js:?} rust {ours:?}"));
            }
        }
        let js = case["python"].as_str().unwrap();
        let ours = python_stdin_command(command, &|_| false, true).map_or("", |f| f.reason.name());
        if js != ours {
            wrong.push(format!("python {command:?}: js {js:?} rust {ours:?}"));
        }
    }
    println!("{} command strings compared", cases.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
