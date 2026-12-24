//! Asks the kit's own JavaScript a question.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::side::kit_root;

/// Runs `script` as an ES module in the kit's root with `input` in scope, and reads what it passes to `print`.
pub fn node(script: &str, input: &Value) -> Value {
    let program = format!(
        "import {{ readFileSync }} from 'node:fs';\nconst input = JSON.parse(readFileSync(0, 'utf8'));\nconst print = (v) => process.stdout.write(JSON.stringify(v));\n{script}"
    );
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", &program])
        .current_dir(kit_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node");
    child.stdin.take().expect("stdin").write_all(input.to_string().as_bytes()).expect("input");
    let done = child.wait_with_output().expect("node");
    assert!(done.status.success(), "the kit's JavaScript failed");
    serde_json::from_slice(&done.stdout).expect("node printed JSON")
}
