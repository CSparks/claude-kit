//! The clean-room gate on a fixture project and a fixture agent transcript. Commands are data and are never run.

use std::process::Command;

use hook_clean_room_gate::CHECK;
use hook_core::testing::{TempDir, TestCall};
use serde_json::{json, Value};

/// A brief that talks about clean rooms and quotes the tag without carrying one.
const UNTAGGED: &str = "[job: fix]\nTicket KIT-T2444: a gate should read [clean-room] in the brief. A clean-room agent ran an over-wide q code.\nUse [clean-room: <reason>] to turn it on; never write [clean-room: x] mid-sentence.";

struct Project {
    temp: TempDir,
}

impl Project {
    /// A committed project with a closed folder and glob, and an agent whose brief is `brief` after an attachment row.
    fn new(brief: &str) -> Project {
        let project = Project { temp: TempDir::new("cleanroom") };
        for (file, text) in [
            ("repo/.ai/config.yml", "closed_paths:\n  - vendor/closed # theirs\n  - \"src/**/*.h\"\n"),
            ("repo/vendor/closed/voice.cpp", "x\n"),
            ("repo/src/dsp/one.h", "x\n"),
            ("repo/src/open.cpp", "x\n"),
        ] {
            project.temp.write(file, text);
        }
        let done = Command::new("git").args(["init", "-q"]).current_dir(project.temp.path("repo")).output().expect("git");
        assert!(done.status.success());
        let rows = [
            json!({ "type": "attachment", "attachment": { "prompt": "[clean-room: not the brief]" } }),
            json!({ "type": "user", "message": { "content": brief } }),
        ];
        project.temp.write("session/subagents/agent-a1.jsonl", &rows.map(|row| row.to_string()).join("\n"));
        project
    }

    fn tagged() -> Project {
        Project::new(&format!("[job: fix]\n{}\n[clean-room: rewriting the voice]\n", "long brief ".repeat(600)))
    }

    fn refuses(&self, tool: &str, input: Value, agent: &str) -> bool {
        let payload = json!({
            "hook_event_name": "PreToolUse",
            "tool_name": tool,
            "tool_input": input,
            "agent_id": agent,
            "transcript_path": self.temp.path("session.jsonl"),
        });
        let answer = TestCall::new(payload).cwd(&self.temp.path("repo")).run(CHECK).expect("judged");
        answer.is_refusal()
    }

    fn shell(&self, command: &str) -> bool {
        self.refuses("Bash", json!({ "command": command }), "a1")
    }
}

#[test]
fn an_unswitched_search_is_refused_and_a_switched_one_passes() {
    let project = Project::tagged();
    for command in [
        "q code voice",
        "q sym a; q file b --clean-room",
        "cd src && q lines open.cpp",
        "node \"/k/scripts/q.mjs\" code voice",
        "echo $(q code voice)",
        "bash -c \"q code voice\"",
        "q code -- --clean-room",
        "q fts voice",
        "q value src/open.json voice",
        "q records | wc -l",
        "code-graph --query surface src",
    ] {
        assert!(project.shell(command), "{command}");
    }
    for command in ["q code voice --clean-room", "q code \"a|b\" --regex --clean-room | wc -l", "q value src/open.json voice --clean-room", "q show KIT-T1", "cargo check"] {
        assert!(!project.shell(command), "{command}");
    }
}

#[test]
fn closed_files_are_not_read_by_any_tool() {
    let project = Project::tagged();
    for file in ["vendor/closed/voice.cpp", "src/dsp/one.h", "src/../vendor/closed/voice.cpp"] {
        assert!(project.refuses("Read", json!({ "file_path": project.temp.path(&format!("repo/{file}")) }), "a1"), "{file}");
    }
    assert!(!project.refuses("Read", json!({ "file_path": project.temp.path("repo/src/open.cpp") }), "a1"));
    assert!(project.refuses("Grep", json!({ "pattern": "x", "path": project.temp.path("repo/vendor/closed/voice.cpp") }), "a1"));
    assert!(project.refuses("Grep", json!({ "pattern": "x" }), "a1"));
    assert!(!project.refuses("Grep", json!({ "pattern": "x", "path": project.temp.path("repo/src/open.cpp") }), "a1"));
    for command in ["cat vendor/closed/voice.cpp", "sed -n 1,9p src/dsp/one.h", "git show HEAD:vendor/closed/voice.cpp", "cd vendor/closed && cat voice.cpp", "cat ven\"dor\"/closed/voice.cpp", r"cat ven\dor/clo'se'd/voice.cpp", "cat ven`dor/closed/voice.cpp", "cat ven^dor/closed/voice.cpp", "cat ven\\\ndor/closed/voice.cpp", "cat $'vendor'/closed/voice.cpp", r"cat $'ven\x64or/closed/voice.cpp'", "echo a # it's\ncat ven\"dor\"/closed/voice.cpp # '"] {
        assert!(project.shell(command), "{command}");
    }
    for command in ["cat src/open.cpp", "sed s:a:b: src/open.cpp", "echo x // a comment", "cat src/none.cpp"] {
        assert!(!project.shell(command), "{command}");
    }
}

#[cfg(windows)]
#[test]
fn another_spelling_of_a_closed_file_is_closed_too() {
    let project = Project::tagged();
    for command in ["cat vendor/closed./voice.cpp", "cat src/dsp/one.h::$DATA", "cat 'src/dsp/one.h.'", "cat //localhost/d$/repo/vendor/closed/voice.cpp", r"type \\localhost\d$\repo\x"] {
        assert!(project.shell(command), "{command}");
    }
    let folders_with_a_colon = ["vendor::$INDEX_ALLOCATION/closed/voice.cpp", r"vendor:$I30:$INDEX_ALLOCATION\closed\voice.cpp", "vendor/closed::$INDEX_ALLOCATION/voice.cpp"];
    for file in folders_with_a_colon {
        assert!(project.shell(&format!("cat '{file}'")), "{file}");
        for (tool, field) in [("Read", "file_path"), ("Grep", "path")] {
            assert!(project.refuses(tool, json!({ "pattern": "x", field: project.temp.path(&format!("repo/{file}")) }), "a1"), "{tool} {file}");
        }
    }
    for command in ["cat http://../vendor/closed/voice.cpp", "cat a/xx:y/../../vendor/closed/voice.cpp", "git show HEAD:src/../vendor/closed/voice.cpp"] {
        assert!(project.shell(command), "{command}");
    }
    for command in ["git show HEAD:src/open.cpp", "curl https://example.org/a/b", "sed s:a/b:c: src/open.cpp"] {
        assert!(!project.shell(command), "{command}");
    }
}

#[test]
fn an_address_of_a_file_is_refused_unread() {
    let project = Project::tagged();
    let root = project.temp.path("repo").replace('\\', "/");
    let below = root.trim_start_matches('/');
    for command in [
        format!("curl file:///{below}/vendor/closed/voice.cpp"),
        format!("curl FILE://localhost/{below}/src/open.cpp"),
        format!("curl --url=file:///{below}/%76endor/closed%2Fvoice.cpp"),
        format!("curl \"file:///{below}/src/open.cpp\""),
        format!("curl file:///{}/vendor/closed/voice.cpp", below.replacen(':', "%7C", 1)),
        "cat file:/../vendor/closed/voice.cpp".to_string(),
        "cat 'File:/../vendor/closed/voice.cpp'".to_string(),
        "curl ftp://example.org/a/b".to_string(),
    ] {
        assert!(project.shell(&command), "{command}");
    }
    for command in ["curl https://example.org/vendor/closed/voice.cpp", "git clone ssh://git@example.org/a/b", "echo profile: x", "grep -c file src/open.cpp"] {
        assert!(!project.shell(command), "{command}");
    }
    let hidden = [
        "curl '{file:///C%7C/dev/x/vendor/closed/voice.cpp}'",
        "curl 'fil{e}:///C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl '[f-f]ile:///C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl '[f-f]ile:/C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl 'fil{e:/C%7C/dev/x/vendor/closed/voice.cpp}'",
        "curl '{http://example.org/a,FILE:///C%7C/dev/x/vendor/closed/voice.cpp}'",
        "curl 'x,file:C%7C/dev/x'",
        "curl fil\"\"e:///C%7C/dev/x/vendor/closed/voice.cpp",
        "curl gopher://example.org/a",
        "curl 'fil{e:}///C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl 'fil{e:}/C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl '[f-f]ile{:}///C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl '[a-z]ile{:}/dev/x/vendor/closed/voice.cpp'",
        "curl '{http,file}{:,x}/C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl fi\"l\"e:/C%7C/dev/x/vendor/closed/voice.cpp",
        "curl fi'le':/C%7C/dev/x/vendor/closed/voice.cpp",
        r"curl fi\le:/C%7C/dev/x/vendor/closed/voice.cpp",
        "curl --url=\"fi\"le:/C%7C/dev/x/vendor/closed/voice.cpp",
        "curl \"file\"\":\"C%7C/dev/x/vendor/closed/voice.cpp",
        "curl fi`le:/C%7C/dev/x/vendor/closed/voice.cpp",
        "curl fi\\\nle:/C%7C/dev/x/vendor/closed/voice.cpp",
        "cmd /c curl fi^le:/C%7C/dev/x/vendor/closed/voice.cpp",
        r"curl $'fi\x6ce:/C%7C/dev/x/vendor/closed/voice.cpp'",
        r"curl $'\146ile:/C%7C/dev/x/vendor/closed/voice.cpp'",
        "curl fi\"l{e:\"}/dev/x/vendor/closed/voice.cpp",
        "curl 'fi[L-a]e:/dev/x'",
        r"curl 'fil{e\},x}:/dev/x'",
        "echo a # it's\ncurl fi\"l\"e:/dev/x # '",
        "cat <<E\nit's\nE\ncurl fi\"l\"e:/dev/x\necho '",
        "f=file: ; curl $f/dev/x",
        "f=file ; curl $f:/dev/x",
        "echo it's",
        "echo $'a\\nb'",
        "echo \"fi`u{6c}e\"",
        "echo \u{2018}a\u{2019}",
        "echo \u{201e}a\u{201c}",
        "curl f{i,x}le",
        "curl [a-f]ile",
        "curl \"a\"'-x:/{b}'",
    ];
    let plain = [
        "git commit -m \"The gate can't stick: a/b holds [KIT-T1], see https://example.org/a\"",
        "curl -H 'Accept: x' -o target/a 'https://example.org/{a,b}/[1-3]'",
        r"q code 'fn [a-z]+::new\(' --regex --clean-room",
        r"q code '^\s*use [a-z_]+::[A-Z]' --regex --path src --clean-room",
        "curl localhost:8080/a",
        r"sed 's/a\.b\/c: d/e/' src/none.cpp",
        "git log --format='%h %an: %s'",
        "echo \"it's 50%: file\"","curl https://example.org/a?b=c://d", "docker run -v ${PWD}:/app x", "git show HEAD@{1}:src/none.cpp", "echo [file: x]", "echo profile:/a"];
    let judged = |list: &str| {
        for command in hidden {
            assert!(project.shell(command), "{list} list: {command}");
        }
        for command in plain {
            assert!(!project.shell(command), "{list} list: {command}");
        }
    };
    judged("with a");
    project.temp.write("repo/.ai/config.yml", "ids:\n  key: \"T\"\n");
    judged("without a");
    // Every file is closed there, so an address that may name one is refused too.
    for command in [
        format!("curl file:///{below}/src/open.cpp"),
        format!("curl file:/{below}/src/%6Fpen.cpp"),
        format!("curl --url=FILE:///{below}/%73rc/open.cpp"),
        format!("curl file:{}/src/open.cpp", root.replacen(':', "%3A", 1)),
        "curl file:src/%6Fpen.cpp".to_string(),
        "curl file:src/open.cpp".to_string(),
        r"curl 'file:\src\%6Fpen.cpp'".to_string(),
    ] {
        assert!(project.shell(&command), "without a list: {command}");
    }
    for command in ["echo file: x", "echo file:none"] {
        assert!(!project.shell(command), "without a list: {command}");
    }
    project.temp.write("repo/.ai/config.yml", "closed_paths:\n  - vendor/closed\n");
    if let Some((drive, path)) = root.split_once(":/").filter(|_| cfg!(windows)) {
        let far = format!("cat {drive}://{path}/vendor/closed/voice.cpp");
        assert!(project.shell(&far) && !project.shell(&format!("cat {drive}://{path}/src/open.cpp")), "{far}");
    }
}

#[test]
fn a_wrapped_search_is_held_to_the_switch_too() {
    let project = Project::tagged();
    for command in ["timeout 30 q code voice", "builds --run \"q code voice\" --out target/x", "nice -n 5 /k/bin/q sym voice", "kit q code voice", "/k/bin/kit-q.exe code voice", "kit builds --run \"kit q code voice\""] {
        assert!(project.shell(command), "{command}");
    }
    for command in [
        "bash -c \"echo a # b\" q code voice",
        "bash -c \"q code voice\" --clean-room",
        "bash -c \"q code voice\" x --clean-room",
        "timeout 9 bash -c \"cargo check\" ; sh -c \"q code voice\"",
        "bash -c \"echo a\" bash -c \"q code voice\" --clean-room",
        "cmd /c q code voice",
    ] {
        assert!(project.shell(command), "{command}");
    }
    for command in ["bash -c \"q code voice --clean-room\" x", "cmd /c q code voice --clean-room", "bash -c \"cargo check\" a b"] {
        assert!(!project.shell(command), "{command}");
    }
    assert!(!project.shell("timeout 30 q code voice --clean-room") && !project.shell("kit q code voice --clean-room"));
}

#[test]
fn a_project_with_no_list_is_read_by_nobody_tagged() {
    let project = Project::tagged();
    project.temp.write("repo/.ai/config.yml", "ids:\n  key: \"T\"\n");
    assert!(project.refuses("Read", json!({ "file_path": project.temp.path("repo/src/open.cpp") }), "a1"));
    assert!(project.shell("cat src/open.cpp"));
    assert!(!project.shell("cargo check"));
    assert!(!Project::new(UNTAGGED).shell("cat src/open.cpp"));
}

#[test]
fn a_long_command_is_judged_within_the_budget() {
    let project = Project::tagged();
    let command = format!("echo {} > /dev/null http://example.org/a/b", "src/open.cpp ".repeat(300));
    let payload = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": command },
        "agent_id": "a1",
        "transcript_path": project.temp.path("session.jsonl"),
    });
    let answer = TestCall::new(payload).cwd(&project.temp.path("repo")).assert_within(CHECK, CHECK.budget()).expect("judged");
    assert!(!answer.is_refusal());
}

/// A check runs inside the hook service, where a stack that runs over takes every check down with it.
#[test]
fn no_command_makes_the_gate_go_deep() {
    const MANY: usize = 20_000;
    let project = Project::tagged();
    let judged = |command: String| {
        let small_stack = std::thread::Builder::new().stack_size(1 << 20);
        std::thread::scope(|scope| small_stack.spawn_scoped(scope, || project.shell(&command)).expect("a thread").join().expect("judged"))
    };
    assert!(judged(format!("curl {}file:/a", "{".repeat(MANY))));
    assert!(judged(format!("curl {}file:/a", "[".repeat(MANY))));
    assert!(judged(format!("{}true", "bash -c ".repeat(MANY))));
    assert!(!judged(format!("echo {}", "{".repeat(MANY))));
    assert!(!judged("bash -c \"sh -c 'cargo check'\"".to_string()));
}

#[test]
fn the_main_thread_and_an_untagged_brief_pass() {
    let tagged = Project::tagged();
    assert!(!tagged.refuses("Bash", json!({ "command": "q code voice" }), ""));
    let untagged = Project::new(UNTAGGED);
    assert!(!untagged.shell("q code voice"));
    assert!(!untagged.shell("cat vendor/closed/voice.cpp"));
}
