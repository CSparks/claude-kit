//! What a writer's compile commands leave outside the check record, which holds only finished verdicts: when the writer
//! last sent one, and its passing private compiles (`cargo rustc ... --cfg`), the only ones that read a file no build
//! links. Neither marks a crate nor clears one.

use kit_base::Env;
use kit_store::frameworks::check_roots::outermost_root;
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

use super::cargo_compiles;

fn slot(writer: &str) -> String {
    format!("private-check-{}", writer.replace('|', "-"))
}

fn sent_slot(writer: &str) -> String {
    format!("compile-sent-{}", writer.replace('|', "-"))
}

/// Records that `writer` sent a command that compiles, run here or handed to `builds --run`, whatever became of it.
pub fn record_sent(turns: &TurnStore, root: &str, writer: &str, command: &str, sent_at: i64, env: &Env) {
    let detached = command.contains("builds") && command.contains("--run") && command.contains("cargo ");
    if detached || !cargo_compiles(command).is_empty() {
        turns.write(&outermost_root(root, env), &Value::from(sent_at), &sent_slot(writer));
    }
}

/// When `writer` last sent a compile, 0 with none.
pub fn sent_at(turns: &TurnStore, root: &str, writer: &str, env: &Env) -> i64 {
    turns.read(&outermost_root(root, env), &sent_slot(writer)).and_then(|value| value.as_i64()).unwrap_or(0)
}

/// The package a private compile names; none for any other command.
fn package_of(command: &str) -> Option<&str> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let cargo = words.iter().position(|word| word.ends_with("cargo") || word.ends_with("cargo.exe"))?;
    let args = &words[cargo + 1..];
    if args.first() != Some(&"rustc") || !args.contains(&"--cfg") {
        return None;
    }
    args.iter().position(|word| *word == "-p").and_then(|at| args.get(at + 1)).copied()
}

fn held(turns: &TurnStore, root: &str, writer: &str) -> Map<String, Value> {
    turns.read(root, &slot(writer)).and_then(|value| value.as_object().cloned()).unwrap_or_default()
}

/// Records a command whose output shows it ran to its end, when it is a private compile.
pub fn record_private(turns: &TurnStore, root: &str, writer: &str, command: &str, passed_at: i64, env: &Env) {
    let Some(package) = package_of(command) else { return };
    let top = outermost_root(root, env);
    let mut passed = held(turns, &top, writer);
    passed.insert(package.to_string(), Value::from(passed_at));
    turns.write(&top, &Value::Object(passed), &slot(writer));
}

/// When `writer`'s newest private compile of `package` passed, 0 with none.
pub fn private_passed_at(turns: &TurnStore, root: &str, writer: &str, package: &str, env: &Env) -> i64 {
    held(turns, &outermost_root(root, env), writer).get(package).and_then(Value::as_i64).unwrap_or(0)
}
