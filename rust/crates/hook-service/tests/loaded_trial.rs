//! The alarm line of `hooks/hooks.json` ("KIT GATES OFF") with the program of the published copy in place of the script, in a
//! session of its own: the real Claude Code, a plugin folder and settings that are thrown away, and a stand-in for the model.
//! Nothing of the live plugin is written. It needs `claude` on the PATH:
//! `cargo test -p hook-service --test loaded_trial -- --ignored`.

mod machine;
mod stand_in;

use std::fs;
use std::process::Command;

use machine::{kit_root, Machine, PROGRAM};
use serde_json::{json, Value};
use stand_in::{model, plugin, session, shell};

const CLIENT: &str = env!("CARGO_BIN_EXE_kit-hook");
const EXE: &str = std::env::consts::EXE_SUFFIX;
const ALARM: &str = "KIT GATES OFF";
const MODULE: &str = "./service-module/module.js";

/// The line under trial. The plugin's folder may be a checkout, which holds no program, so it leads to the published copy.
fn ours() -> Value {
    json!({ "type": "command", "command": "${CLAUDE_PLUGIN_DATA}/../../../claude-kit-runtime/current/bin/kit-hook", "args": ["loaded"], "timeout": 60 })
}

fn todays() -> Value {
    json!({ "type": "command", "command": "node \"${CLAUDE_PLUGIN_ROOT}/hooks/service-module/loaded.mjs\"" })
}

/// How the module of the thrown away plugin stands.
#[derive(Clone, Copy, PartialEq)]
enum Module {
    Loads,
    Missing,
    Throws,
}

/// One session on `line`: what its hook lines answered, and every message the model was sent.
fn run(line: &Value, module: Module, is_published: bool) -> (Vec<Value>, String) {
    let machine = Machine::new().with("KIT_HOOKS_IDLE_MS", "60000").with("KIT_HOOKS_GONE_MS", "30000");
    if is_published {
        let programs = [("hook-service", PROGRAM), ("kit-hook", CLIENT)].map(|(name, from)| (format!("{name}{EXE}"), fs::read(from).unwrap()));
        let root = machine.publish("settings/claude-kit-runtime/current", &programs.each_ref().map(|(name, bytes)| (name.as_str(), bytes.as_slice())));
        #[cfg(unix)]
        for (name, _) in &programs {
            fs::set_permissions(format!("{root}/bin/{name}"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        #[cfg(windows)]
        let _ = root;
    }
    assert!(Command::new("git").args(["init", "-q", &machine.dir.path("repo")]).status().unwrap().success());
    let mut wiring = json!({ "hooks": { "SessionStart": [{ "hooks": [line] }] } });
    if module != Module::Missing {
        wiring["modules"] = json!([MODULE]);
    }
    let folder = plugin(&machine, &wiring.to_string());
    for entry in fs::read_dir(format!("{}/hooks/service-module", kit_root())).unwrap().flatten().filter(|entry| entry.path().is_file()) {
        machine.dir.write(&format!("plugin/hooks/service-module/{}", entry.file_name().to_string_lossy()), &fs::read_to_string(entry.path()).unwrap());
    }
    if module == Module::Throws {
        machine.dir.write("plugin/hooks/service-module/module.js", "throw new Error('broken on purpose')\n");
    }
    let (port, turns) = model(vec![shell("git checkout -b other"), shell("echo it-ran")], vec![]);
    let runtime = machine.dir.path("settings/claude-kit-runtime");
    let printed = session(&machine, &folder, port, &["go"], &[("CLAUDE_KIT_RUNTIME", &runtime)]);
    let answered = printed.into_iter().filter(|row| row["subtype"] == "hook_response" && row["hook_event"] == "SessionStart").collect();
    let asked = turns.lock().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    (answered, asked)
}

fn brief(answered: &[Value]) -> String {
    answered.iter().map(|row| format!("{} exit {} out {:.160} err {:.300}", row["outcome"], row["exit_code"], row["stdout"].to_string(), row["stderr"].to_string())).collect::<Vec<_>>().join(" | ")
}

fn is_alarmed((answered, asked): &(Vec<Value>, String)) -> bool {
    assert!(answered.iter().all(|row| row["outcome"] == "success"), "{}", brief(answered));
    asked.contains(ALARM) && answered.iter().any(|row| row.to_string().contains("systemMessage"))
}

#[test]
#[ignore = "starts Claude Code"]
fn a_module_that_loads_leaves_the_line_silent_and_judges() {
    let told = run(&ours(), Module::Loads, true);
    println!("{}", brief(&told.0));
    assert!(!is_alarmed(&told) && !told.1.contains(ALARM));
    let results: Vec<String> = told.1.split("\"tool_result\"").skip(1).map(|text| text.chars().take(600).collect()).collect();
    assert!(told.1.contains("BLOCKED: a second branch") && told.1.contains("it-ran"), "{results:#?}");
}

#[test]
#[ignore = "starts Claude Code"]
fn a_module_that_is_missing_or_throws_is_told_by_both_lines() {
    for (line, name) in [(todays(), "the script"), (ours(), "the program")] {
        for (module, state) in [(Module::Missing, "missing"), (Module::Throws, "throws")] {
            let told = run(&line, module, true);
            println!("{name}, module {state}: {}", brief(&told.0));
            assert!(is_alarmed(&told), "{name}, {state}: {}", told.1);
        }
    }
}

#[test]
#[ignore = "starts Claude Code"]
fn a_machine_without_the_published_copy_shows_an_error() {
    let (answered, asked) = run(&ours(), Module::Missing, false);
    println!("{} | the model was told: {}", brief(&answered), asked.contains(ALARM));
    assert!(answered.iter().any(|row| row["outcome"] != "success"), "{}", brief(&answered));
}
