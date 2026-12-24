//! One node process per comparison: the JavaScript answers for a list of inputs.

use std::process::Command;

use serde_json::Value;

pub fn kit_root() -> String {
    let manifest = env!("CARGO_MANIFEST_DIR");
    kit_base::jspath::resolve(kit_base::jspath::Style::native(), manifest, &["../../.."])
}

/// What an ES module run in the kit's root prints, as JSON; `input` is in scope.
pub fn node(script: &str, input: &Value) -> Value {
    let program = format!("const input = JSON.parse(process.argv[1]);\n{script}");
    let output = Command::new("node")
        .args(["--input-type=module", "-e", &program, &input.to_string()])
        .current_dir(kit_root())
        .output()
        .expect("node");
    assert!(output.status.success(), "node: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("node printed JSON")
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
