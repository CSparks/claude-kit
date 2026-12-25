//! Codex's hook lines, run as Codex runs them, by a stand-in for Codex: this test puts the plugin's folder into the line, gives
//! it to the shell and reads what comes back. Two services at most, one after the other, and one short program an event; all
//! end with the test. The commands and patches are data: nothing runs one.

mod machine;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Instant, UNIX_EPOCH};

use hook_core::{wiring, Event};
use hook_service::codex::PATCH;
use machine::{kit_root, link, Machine, PROGRAM};
use serde_json::{json, Value};

const WIRING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../hooks/codex/hooks.json");
const CLIENT: &str = env!("CARGO_BIN_EXE_kit-hook");
const EXE: &str = std::env::consts::EXE_SUFFIX;
/// Those Claude Code reports and Codex does not.
const NOT_IN_CODEX: [Event; 1] = [Event::PostToolUseFailure];

fn events() -> impl Iterator<Item = Event> {
    Event::ALL.into_iter().filter(|event| !NOT_IN_CODEX.contains(event))
}

/// The tools of an event's lines; an empty text is every tool.
fn matcher(event: Event) -> String {
    if !matches!(event, Event::PreToolUse) {
        return String::new();
    }
    let mut tools: Vec<&str> = Vec::new();
    for tool in wiring::wired().filter(|line| line.event == event).flat_map(|line| line.matcher.split('|')) {
        if !tools.contains(&tool) && !wiring::hooks_for(event, tool).is_empty() {
            tools.push(tool);
        }
    }
    tools.push(PATCH);
    tools.join("|")
}

fn expected() -> Value {
    let hooks = events().map(|event| {
        let edition = if matches!(event, Event::PreToolUse | Event::PostToolUse) { " $PSEdition" } else { "" };
        let mut line = json!({
            "type": "command",
            "command": format!("sh \"${{PLUGIN_ROOT}}/hooks/codex/kit-hook.sh\" {event}"),
            "commandWindows": format!("cmd /d /c \"${{PLUGIN_ROOT}}\\hooks\\codex\\kit-hook.cmd\" {event}{edition}"),
        });
        if matches!(event, Event::SessionStart | Event::SubagentStart) {
            line["additionalContextLimit"] = 0.into();
        }
        if event == Event::PreToolUse {
            line["onFailure"] = "block".into();
        }
        let mut group = json!({ "hooks": [line] });
        if !matcher(event).is_empty() {
            group["matcher"] = matcher(event).into();
        }
        (event.name().to_string(), json!([group]))
    });
    json!({
        "description": "The hook lines of Codex, one an event: kit-hook has the hook service judge it. Made from rust/crates/hook-core; cargo test -p hook-service --test codex prints it when the two differ.",
        "hooks": hooks.collect::<serde_json::Map<_, _>>(),
    })
}

/// Codex refuses a file with any other key at the top, and then loads no hook of it.
#[test]
fn the_wiring_names_every_event_codex_has_once() {
    let held: Value = serde_json::from_slice(&fs::read(WIRING).unwrap_or_default()).unwrap_or_default();
    assert!(held == expected(), "hooks/codex/hooks.json has to hold:\n{}", serde_json::to_string_pretty(&expected()).unwrap());
    let plugin: Value = serde_json::from_slice(&fs::read(format!("{}/.codex-plugin/plugin.json", kit_root())).unwrap()).unwrap();
    assert_eq!(plugin["hooks"], "./hooks/codex/hooks.json");
}

struct Codex {
    machine: Machine,
    plugin: String,
    /// Empty: neither it nor a home folder is known.
    runtime: String,
}

fn context(said: &Value) -> &str {
    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap_or("")
}

#[derive(Clone, Copy)]
enum Shell {
    Cmd,
    PowerShell,
    Sh,
}

const SHELLS: &[Shell] = if cfg!(windows) { &[Shell::PowerShell, Shell::Cmd] } else { &[Shell::Sh] };

/// As Codex 0.179.0 gives a hook line to each shell (hooks/src/engine/command_runner.rs, `build_command`).
fn through(shell: Shell, line: &str) -> Command {
    match shell {
        Shell::PowerShell => {
            let mut command = Command::new("powershell");
            let script = format!("{line}\nif ($?) {{ exit 0 }}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nexit 1");
            command.args(["-NoProfile", "-Command", &script]);
            command
        }
        Shell::Sh => {
            let mut command = Command::new("sh");
            command.args(["-c", line]);
            command
        }
        Shell::Cmd => {
            let mut command = Command::new("cmd");
            #[cfg(windows)]
            std::os::windows::process::CommandExt::raw_arg(&mut command, format!("/C \"{line}\""));
            command
        }
    }
}

/// Every file below `dir` with its size and time, as Codex's fingerprint of a plugin sees a change.
fn files(dir: &str) -> BTreeMap<String, (u64, u128)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let (path, meta) = (entry.path().to_string_lossy().into_owned(), entry.metadata().unwrap());
        if meta.is_dir() {
            found.extend(files(&path));
        } else {
            found.insert(path, (meta.len(), meta.modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        }
    }
    found
}

impl Codex {
    /// Codex with the plugin installed, on a machine whose kit is published in folders with a blank in their names.
    fn new() -> Codex {
        let mut machine = Machine::new().with("KIT_HOOKS_IDLE_MS", "60000").with("KIT_HOOKS_GONE_MS", "30000");
        // What lies in the temporary folder may be deleted, and the repo is no such thing here.
        for name in ["TEMP", "TMP", "TMPDIR"] {
            let temp = machine.dir.path("tmp");
            fs::create_dir_all(&temp).unwrap();
            machine = machine.with(name, &temp);
        }
        assert!(Command::new("git").args(["init", "-q", &machine.dir.path("repo")]).status().unwrap().success());
        let plugin = machine.dir.path("codex home/plugin");
        let lines = fs::read_dir(format!("{}/hooks/codex", kit_root())).unwrap().map(|entry| format!("hooks/codex/{}", entry.unwrap().file_name().to_string_lossy()));
        for name in lines.chain([".codex-plugin/plugin.json".to_string()]) {
            machine.dir.write(&format!("codex home/plugin/{name}"), &fs::read_to_string(format!("{}/{name}", kit_root())).unwrap());
        }
        let runtime = machine.dir.path("a home/runtime");
        Codex { machine, plugin, runtime }
    }

    fn publish(&self) -> String {
        let programs = [("hook-service", fs::read(PROGRAM).unwrap()), ("kit-hook", fs::read(CLIENT).unwrap())];
        let named: Vec<(String, &[u8])> = programs.iter().map(|(name, bytes)| (format!("{name}{EXE}"), bytes.as_slice())).collect();
        let named: Vec<(&str, &[u8])> = named.iter().map(|(name, bytes)| (name.as_str(), *bytes)).collect();
        let root = self.machine.publish("a home/runtime/abc1234", &named);
        #[cfg(unix)]
        for (name, _) in &named {
            fs::set_permissions(format!("{root}/bin/{name}"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        link(&root, &self.machine.dir.path("a home/runtime/current"));
        root
    }

    /// `current` leads to a copy that has no hook lines for Codex, as after a step back.
    fn publish_before_the_program(&self, unlink: &dyn Fn()) {
        unlink();
        self.machine.dir.write("a home/runtime/bbb2222/scripts/q.mjs", "");
        link(&self.machine.dir.path("a home/runtime/bbb2222"), &format!("{}/current", self.runtime));
    }

    /// What the event's line prints, null for nothing. It ends well, says nothing on standard error and prints JSON or nothing:
    /// anything else is a failed hook for Codex.
    fn fire(&self, shell: Shell, event: Event, more: Value) -> Value {
        let wiring: Value = serde_json::from_slice(&fs::read(format!("{}/hooks/codex/hooks.json", self.plugin)).unwrap()).unwrap();
        let line = wiring["hooks"][event.name()][0]["hooks"][0][if cfg!(windows) { "commandWindows" } else { "command" }].as_str().unwrap().replace("${PLUGIN_ROOT}", &self.plugin);
        let mut payload = json!({ "session_id": "codex-1", "transcript_path": null, "cwd": self.machine.dir.path("repo"), "hook_event_name": event.name(), "model": "gpt", "permission_mode": "default", "turn_id": "1" });
        payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let session = self.machine.session("codex");
        let mut command = through(shell, &line);
        command.env_clear().envs(self.machine.env().iter()).envs(session.as_object().unwrap().iter().map(|(name, value)| (name, value.as_str().unwrap())));
        command.env("CLAUDE_KIT_RUNTIME", &self.runtime).env("PLUGIN_ROOT", &self.plugin).env("CLAUDE_PLUGIN_ROOT", &self.plugin);
        if self.runtime.is_empty() {
            for name in ["CLAUDE_HOME", "HOME", "USERPROFILE"] {
                command.env_remove(name);
            }
        }
        command.env_remove("CLAUDE_KIT_LIVE").current_dir(self.machine.dir.path("repo"));
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // One that ends without reading its payload closes the pipe.
        let _ = child.stdin.take().unwrap().write_all(payload.to_string().as_bytes());
        let done = child.wait_with_output().unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
        let (stdout, stderr) = (text(&done.stdout), text(&done.stderr));
        assert!(done.status.success() && stderr.is_empty(), "{event}: {} {stdout} {stderr}", done.status);
        let said: Value = if stdout.is_empty() { Value::Null } else { serde_json::from_str(&stdout).unwrap_or_else(|error| panic!("{event}: {error}: {stdout}")) };
        assert!(said.is_null() || said.is_object(), "{event}: {stdout}");
        said
    }

    fn tool(&self, shell: Shell, event: Event, tool: &str, command: &str) -> Value {
        self.fire(shell, event, json!({ "tool_name": tool, "tool_use_id": "t1", "tool_input": { "command": command }, "tool_response": "done" }))
    }

    /// Commands and patches a check refuses, and one it lets pass.
    fn judges(&self, shell: Shell) {
        let store = "*** Begin Patch\n*** Add File: src/a.txt\n+a\n*** Add File: .ai/SESSION.md\n+hand written\n*** End Patch";
        // Each shell's own way: a call read as one of the other shell would pass.
        let delete = if matches!(shell, Shell::PowerShell) { "Remove-Item .git -Recurse -Force" } else { "rm -rf .git" };
        let through_shell = format!("echo hi; apply_patch '{}'", store.replace("*** Add File: .ai", " *** Add File: .ai"));
        for (tool, command) in [("Bash", "python -"), ("Bash", delete), (PATCH, store), ("Bash", &through_shell)] {
            let refused = self.tool(shell, Event::PreToolUse, tool, command);
            let output = &refused["hookSpecificOutput"];
            assert!(output["permissionDecision"] == "deny" && output["permissionDecisionReason"].as_str().unwrap().contains("BLOCKED"), "{command}: {refused}");
        }
        let passed = self.tool(shell, Event::PreToolUse, "Bash", "echo one");
        assert_ne!(passed["hookSpecificOutput"]["permissionDecision"], "deny", "{passed}");
    }
}

#[test]
fn every_codex_event_is_judged_through_the_shell_with_nothing_written_into_the_plugin() {
    let codex = Codex::new();
    let root = codex.publish();
    let before = files(&codex.plugin);
    let started = codex.fire(SHELLS[0], Event::SessionStart, json!({ "source": "startup" }));
    assert!(context(&started).contains("STANDING RULES"), "{started}");
    let lease = codex.machine.wait_for(|place| place.live());
    assert_eq!(Some(lease.root), kit_base::jspath::realpath(&root), "the service names its folder as the program does");

    for shell in SHELLS {
        codex.judges(*shell);
    }
    let quiet = [
        (Event::PostToolUse, json!({ "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "echo one" }, "tool_response": "one" })),
        (Event::PostToolUse, json!({ "tool_name": PATCH, "tool_use_id": "t2", "tool_input": { "command": "*** Begin Patch\n*** Delete File: gone.txt\n*** End Patch" }, "tool_response": "done" })),
        (Event::UserPromptSubmit, json!({ "prompt": "Fix the lap counter." })),
        (Event::PreCompact, json!({ "trigger": "manual" })),
        (Event::SubagentStart, json!({ "agent_id": "a1", "agent_type": "worker" })),
        (Event::SubagentStop, json!({ "agent_id": "a1", "agent_type": "worker", "stop_hook_active": false, "last_assistant_message": "Done." })),
        (Event::Stop, json!({ "stop_hook_active": false, "last_assistant_message": "Done." })),
        (Event::SessionStart, json!({ "source": "fork" })),
    ];
    for (event, more) in quiet {
        let said = codex.fire(SHELLS[0], event, more);
        assert!(!said.to_string().contains(&format!("no hook of this {event} event ran")), "{said}");
    }
    let fallbacks = fs::read_to_string(codex.machine.dir.path("lease/fallbacks.jsonl")).unwrap_or_default();
    assert_eq!(fallbacks.lines().count(), 1, "only the first event, which started the service: {fallbacks}");
    assert_eq!(files(&codex.plugin), before, "Codex would drop its approval of every hook");
}

#[test]
fn with_no_service_the_program_judges_and_with_no_program_the_start_says_so() {
    let codex = Codex::new();
    let shell = SHELLS[0];
    let start = codex.fire(shell, Event::SessionStart, json!({ "source": "startup" }));
    assert!(context(&start).contains("KIT GATES OFF") && start["systemMessage"].as_str().unwrap().contains("KIT GATES OFF"), "{start}");
    assert_eq!(codex.tool(shell, Event::PreToolUse, "Bash", "echo one"), Value::Null);

    codex.publish();
    codex.machine.dir.write("lease/off", "");
    let start = codex.fire(shell, Event::SessionStart, json!({ "source": "startup" }));
    assert!(context(&start).contains("switched off by its `off` file") && context(&start).contains("STANDING RULES"), "{start}");
    codex.judges(shell);
}

/// Starts no service: no program is reached.
#[test]
fn a_call_is_refused_when_the_published_program_is_lost_and_passes_on_a_copy_from_before_it() {
    let mut codex = Codex::new();
    let lost = |codex: &Codex, how: &str| {
        for shell in SHELLS {
            let call = codex.tool(*shell, Event::PreToolUse, "Bash", "echo one");
            let output = &call["hookSpecificOutput"];
            assert!(output["permissionDecision"] == "deny" && output["permissionDecisionReason"].as_str().unwrap().contains("npm run publish:runtime"), "{how}: {call}");
        }
        let start = codex.fire(SHELLS[0], Event::SessionStart, json!({ "source": "startup" }));
        assert!(context(&start).contains("KIT PROGRAM LOST"), "{how}: {start}");
        assert_eq!(codex.fire(SHELLS[0], Event::Stop, json!({ "stop_hook_active": false })), Value::Null, "{how}: a turn can end");
    };
    let root = codex.publish();
    let current = format!("{}/current", codex.runtime);
    let unlink = || if cfg!(windows) { fs::remove_dir(&current) } else { fs::remove_file(&current) }.unwrap();
    unlink();
    lost(&codex, "the link is gone");
    link(&root, &current);
    fs::remove_file(format!("{root}/bin/kit-hook{EXE}")).unwrap();
    lost(&codex, "the program is gone from its copy");

    codex.publish_before_the_program(&unlink);
    let start = codex.fire(SHELLS[0], Event::SessionStart, json!({ "source": "startup" }));
    assert!(context(&start).contains("KIT GATES OFF"), "{start}");
    assert_eq!(codex.tool(SHELLS[0], Event::PreToolUse, "Bash", "echo one"), Value::Null);

    codex.runtime.clear();
    lost(&codex, "no home folder is known");
}

/// Prints; the time of a program start is the machine's.
#[test]
fn the_time_of_one_call() {
    let codex = Codex::new();
    codex.publish();
    codex.tool(SHELLS[0], Event::PreToolUse, "Bash", "echo one");
    codex.machine.wait_for(|place| place.live());
    for (name, shell) in SHELLS.iter().map(|shell| (matches!(shell, Shell::PowerShell), *shell)) {
        let mut times: Vec<f64> = (0..7)
            .map(|_| {
                let started = Instant::now();
                codex.tool(shell, Event::PreToolUse, "Bash", "echo one");
                started.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("one call through {}: median {:.0} ms, slowest {:.0} ms", if name { "PowerShell" } else { "the plain shell" }, times[3], times[6]);
    }
}
