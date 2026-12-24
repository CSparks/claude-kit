//! The list itself: how a case is judged against it, and its entries below every hook measured both ways.

use hook_parity::differences::{judge, listed, Difference, Expected};
use hook_parity::{node, Outcome, Side};
use kit_base::{paths, repo_fs};
use serde_json::{json, Value};

const ASKS: &str = r#"
  const { repoTop } = await import('./hooks/lib/repo-fs.mjs');
  const { projectName } = await import('./hooks/lib/paths.mjs');
  print(input.check === 'lib:repo_top' ? repoTop(input.folder) : projectName(input.folder));
"#;

/// The answer as an outcome to judge: the case's folder under its short name, or the fallback to git when there is none.
fn shown(answer: Option<&str>, folder: &str, of: &str) -> Outcome {
    let text = answer.map_or_else(|| "git is asked".to_string(), |a| a.replace(&folder.replace('\\', "/"), of));
    Outcome { stdout: text, ..Outcome::default() }
}

#[test]
fn every_entry_below_the_hooks_still_differs_as_listed() {
    let list = listed();
    for entry in list.iter().filter(|d| d.check.starts_with("lib:")) {
        let side = Side::new("df");
        for (file, text) in entry.input["files"].as_object().expect("files") {
            side.write(file, text.as_str().expect("text"));
        }
        let of = entry.input["of"].as_str().expect("of");
        let folder = format!("{}/{of}", side.dir).replace('\\', "/");
        let folder = if cfg!(windows) { folder.replace('/', "\\") } else { folder };
        let theirs = node(ASKS, &json!({ "check": entry.check, "folder": folder }));
        let ours = match entry.check.as_str() {
            "lib:repo_top" => repo_fs::repo_top(&folder, &side.env),
            "lib:project_name" => Some(paths::project_name(&folder)),
            other => panic!("differences.json: no measurement for {other}"),
        };
        let javascript = shown(theirs.as_str(), &folder, of);
        let rust = shown(ours.as_deref(), &folder, of);
        let found = (javascript != rust).then(|| format!("{:?} / {:?}", javascript.stdout, rust.stdout));
        judge(&list, &entry.check, &entry.input, found.as_deref(), &javascript, &rust).expect("as listed");
    }
}

#[test]
fn only_the_listed_difference_passes() {
    let answer = |status, says: &str| Expected { status: Some(status), says: says.to_string() };
    let list = vec![Difference {
        check: "gate".into(),
        input: json!({ "tool_input": { "command": "x" } }),
        javascript: answer(0, ""),
        rust: answer(2, "BLOCKED"),
        ticket: "KIT-T0".into(),
    }];
    let call = |command: &str| -> Value { json!({ "tool_name": "Bash", "tool_input": { "command": command, "description": "d" } }) };
    let pass = Outcome::default();
    let refuse = Outcome { status: 2, stderr: "BLOCKED: no".into(), ..Outcome::default() };
    let other = Outcome { status: 1, ..Outcome::default() };
    let verdict = |payload: &Value, found, rust: &Outcome| judge(&list, "gate", payload, found, &pass, rust);
    assert_eq!(verdict(&call("y"), None, &pass), Ok(()));
    assert!(verdict(&call("y"), Some("d"), &refuse).is_err(), "a difference nothing lists");
    assert_eq!(verdict(&call("x"), Some("d"), &refuse), Ok(()));
    assert!(verdict(&call("x"), None, &pass).unwrap_err().contains("no longer differs"));
    assert!(verdict(&call("x"), Some("d"), &other).unwrap_err().contains("not as KIT-T0 lists it"));
}
