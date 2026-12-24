//! The cases of hooks/license-guard.test.mjs, with the registries stubbed.

use std::cell::RefCell;

use hook_core::testing::{TempDir, TestCall};
use hook_core::{Answer, Call};
use hook_license_guard::{cargo_packages, judge, npm_packages, Live, Registry, Reply};
use kit_base::{exec, Env};
use serde_json::{json, Value};

/// Answers by package name, and records who was asked.
#[derive(Default)]
struct Stub {
    asked: RefCell<Vec<String>>,
}

impl Registry for Stub {
    fn npm_view(&self, _: &Call, pkg: &str) -> Reply {
        self.asked.borrow_mut().push(format!("npm {pkg}"));
        match pkg {
            "lodash" => Reply::Text("\"MIT\"\n".into()),
            "gpl-pkg" => Reply::Text("\"GPL-3.0\"\n".into()),
            "bare-pkg" => Reply::Text(String::new()),
            "see-pkg" => Reply::Text("\"SEE LICENSE IN x\"".into()),
            "old-pkg" => Reply::Text("{\"type\":\"MIT\"}".into()),
            "both-pkg" => Reply::Text("\"MIT AND GPL-3.0\"".into()),
            "either-pkg" => Reply::Text("\"MIT OR GPL-3.0\"".into()),
            "closed-pkg" => Reply::Text("\"UNLICENSED\"".into()),
            "freed-pkg" => Reply::Text("\"Unlicense\"".into()),
            "bsd-pkg" => Reply::Text("\"BSD-3-Clause\"".into()),
            "no-tool" => Reply::NoTool("npm"),
            _ => Reply::Failed,
        }
    }

    fn crate_record(&self, _: &Call, pkg: &str) -> Reply {
        self.asked.borrow_mut().push(format!("crate {pkg}"));
        match pkg {
            "copyleft" => Reply::Text("{\"crate\":{\"license\":\"MPL-2.0\"}}".into()),
            "unnamed" => Reply::Text("{\"crate\":{\"license\":null}}".into()),
            _ => Reply::Text("{\"errors\":[]}".into()),
        }
    }
}

struct Repo(TempDir);

impl Repo {
    fn new(adopt: bool) -> Repo {
        let dir = TempDir::new("license-guard");
        let env = Env::from_process();
        assert!(exec::git_try(&["init", "-q"], &dir.path(""), &env).ok);
        if adopt {
            dir.write(".ai/config.yml", "");
        }
        Repo(dir)
    }

    fn call(&self, command: Value) -> TestCall {
        TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } }))
            .cwd(&self.0.path(""))
    }

    fn judged(&self, command: &str) -> (Answer, Vec<String>) {
        let stub = Stub::default();
        let answer = judge(&self.call(json!(command)).build(), &stub).expect("no fault");
        (answer, stub.asked.into_inner())
    }
}

#[test]
fn commands_that_add_nothing_pass_in_silence() {
    let repo = Repo::new(true);
    for command in [
        "",
        "npm run build",
        "git commit -m foo",
        "npm install --save-dev",
        "npm install ./my-local-pkg",
        "npm i /abs https://x.test/p.tgz",
        "pnpm install --frozen-lockfile",
        "pnpm install --filter gpl-pkg",
        "npm install gpl-pkg [allow-license: devtools only]",
        "cargo add",
    ] {
        let (answer, asked) = repo.judged(command);
        assert_eq!(answer, Answer::pass(), "{command}");
        assert!(asked.is_empty(), "{command}: {asked:?}");
    }
}

#[test]
fn an_unadopted_repo_and_the_environment_escape_pass() {
    let bare = Repo::new(false);
    assert_eq!(bare.judged("npm install gpl-pkg"), (Answer::pass(), Vec::new()));

    let repo = Repo::new(true);
    for value in ["1", "true", "YES"] {
        let call = repo.call(json!("npm install gpl-pkg")).env("CLAUDE_KIT_ALLOW_LICENSE", value).build();
        assert_eq!(judge(&call, &Stub::default()).unwrap(), Answer::pass(), "{value}");
    }
    let call = repo.call(json!("npm install gpl-pkg")).env("CLAUDE_KIT_ALLOW_LICENSE", "0").build();
    assert!(judge(&call, &Stub::default()).unwrap().is_refusal());
}

#[test]
fn package_names_are_read_as_the_javascript_reads_them() {
    assert_eq!(npm_packages("npm install @types/node@20 chalk@5.0.0 -D 'quoted-one'"), ["@types/node", "chalk", "quoted-one"]);
    assert_eq!(npm_packages("yarn add a; pnpm add b && npm i c"), ["a", "b", "c"]);
    assert_eq!(npm_packages("npm run build && npm install d"), ["d"]);
    assert_eq!(npm_packages("npm add @scope"), Vec::<String>::new());
    assert_eq!(npm_packages("pnpm i e && pnpm install --filter web f"), ["e", "f"]);
    assert_eq!(npm_packages("npm\u{a0}install g"), ["g"]);
    assert_eq!(npm_packages("xnpm install h"), Vec::<String>::new());
    assert_eq!(cargo_packages("cargo add serde@1 --features derive; cargo build"), ["serde", "derive"]);
}

#[test]
fn a_permissive_or_unfound_package_passes_with_the_ledger_note() {
    let repo = Repo::new(true);
    let (answer, asked) = repo.judged("npm install lodash missing either-pkg && cargo add unnamed gone");
    let note = "\nINFO (license-guard): lodash, missing, either-pkg, unnamed, gone — license OK.\n  Remember to add an entry to THIRD_PARTY_LICENSES if this is a new dep.\n\n";
    assert_eq!(answer, Answer::pass().note(note));
    assert_eq!(asked, ["npm lodash", "npm missing", "npm either-pkg", "crate unnamed", "crate gone"]);
}

#[test]
fn the_refusal_names_each_package_and_the_escape() {
    let repo = Repo::new(true);
    let (answer, _) = repo.judged("npm install gpl-pkg bare-pkg lodash see-pkg old-pkg both-pkg && cargo add copyleft");
    let text = answer.refusal.expect("refused");
    let head = concat!(
        "\nBLOCKED: copyleft or unlicensed dependency (KIT-T022).\n\n",
        "  gpl-pkg  —  copyleft license (license: \"GPL-3.0\")\n",
        "  bare-pkg  —  no license declared (unlicensed)\n",
        "  see-pkg  —  unrecognised license — verify it is permissive before adding (license: \"SEE LICENSE IN x\")\n",
        "  old-pkg  —  unrecognised license — verify it is permissive before adding (license: \"[object Object]\")\n",
        "  both-pkg  —  copyleft license (license: \"MIT AND GPL-3.0\")\n",
        "  copyleft  —  copyleft license (license: \"MPL-2.0\")\n\n",
        "Copyleft contamination of a private/commercial codebase is irreversible.\n",
    );
    assert!(text.starts_with(head), "{text}");
    assert!(text.contains("append [allow-license: <reason>]") && text.contains("(id: license-guard)"), "{text}");
}

#[test]
fn a_missing_program_and_a_command_that_is_no_text_are_faults() {
    let repo = Repo::new(true);
    let (answer, _) = repo.judged("npm install no-tool");
    assert!(!answer.is_refusal() && answer.faults[0].message.starts_with("npm could not be started"), "{answer:?}");
    assert!(judge(&repo.call(json!(7)).build(), &Stub::default()).is_err());
    assert_eq!(judge(&repo.call(json!(null)).build(), &Stub::default()).unwrap(), Answer::pass());
}

/// The real `curl` start, reading a record from a fixture folder.
#[test]
fn a_crate_record_is_read_by_curl() {
    let repo = Repo::new(true);
    repo.0.write("api/serde", "the record");
    let below = repo.0.path("api").replace('\\', "/").replace(' ', "%20");
    let live = Live::with_crates_api(&format!("file:///{}/", below.trim_start_matches('/')));
    let mut call = repo.call(json!("x")).build();
    call.env = Env::from_process();
    assert_eq!(live.crate_record(&call, "serde@1"), Reply::Text("the record".into()));
    assert_eq!(live.crate_record(&call, "absent"), Reply::Failed);
    call.env.set("PATH", &repo.0.path("api"));
    if cfg!(unix) {
        assert_eq!(live.crate_record(&call, "serde"), Reply::NoTool("curl"));
    }
}

/// The real npm start, running a stand-in npm from a fixture home: node on Windows, `npm` from PATH elsewhere.
#[test]
fn npm_is_started_with_the_package_as_an_argument() {
    let repo = Repo::new(true);
    let script = "#!/usr/bin/env node\nprocess.stdout.write(process.argv.slice(2).join(' '));\n";
    repo.0.write("home/node_modules/npm/package.json", "{\"bin\":{\"npm\":\"cli.js\"}}");
    repo.0.write("home/node_modules/npm/cli.js", script);
    let mut call = repo.call(json!("x")).build();
    call.env = Env::from_process();
    call.env.set("USERPROFILE", &repo.0.path("home"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin = repo.0.write("bin/npm", script);
        std::fs::set_permissions(bin, std::fs::Permissions::from_mode(0o755)).expect("executable");
        let path = format!("{}:{}", repo.0.path("bin"), call.env.get("PATH").unwrap_or(""));
        call.env.set("PATH", &path);
    }
    let said = Live::default().npm_view(&call, "a'b c");
    assert_eq!(said, Reply::Text("view a'b c license --json".into()));
}

#[test]
fn unlicensed_is_not_taken_for_unlicense() {
    let repo = Repo::new(true);
    let text = repo.judged("npm install closed-pkg").0.refusal.expect("refused");
    assert!(text.contains("closed-pkg  —  no license declared (unlicensed) (license: \"UNLICENSED\")"), "{text}");
    assert!(!repo.judged("npm install freed-pkg bsd-pkg lodash").0.is_refusal());
}

#[test]
fn a_folder_on_a_share_is_judged_unprobed() {
    let share = |command: &str| {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } });
        judge(&TestCall::new(payload).cwd("//host/share/repo").build(), &Stub::default()).unwrap()
    };
    assert!(share("npm install gpl-pkg").is_refusal());
    assert!(!share("npm install lodash").is_refusal());
}

#[test]
fn a_folder_git_cannot_answer_for_is_judged() {
    let dir = TempDir::new("license-guard-bare");
    let call = || {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "npm install gpl-pkg" } });
        let mut call = TestCall::new(payload).cwd(&dir.path("")).build();
        call.env = Env::from_process();
        judge(&call, &Stub::default()).unwrap()
    };
    assert!(!call().is_refusal(), "a folder in no repo passes");
    dir.write(".git", "damaged");
    assert!(call().is_refusal(), "git cannot read the repository");
}

/// Reads this machine, reaches nothing: `cargo test -p hook-license-guard -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "machine"]
fn this_machines_npm_script_is_found() {
    let env = Env::from_process();
    let script = exec::node_cli("npm", &env.home_dir(), &env).expect("npm is installed");
    assert!(std::path::Path::new(&script).is_file(), "{script}");
}

#[test]
fn an_ordinary_call_touches_nothing() {
    let call = TestCall::new(json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "git status && npm run build" } }))
        .cwd("/no/such/folder")
        .build();
    let stub = Stub::default();
    assert_eq!(judge(&call, &stub).unwrap(), Answer::pass());
    let started = std::time::Instant::now();
    for _ in 0..1000 {
        judge(&call, &stub).unwrap();
    }
    println!("one ordinary call: {:?}", started.elapsed() / 1000);
}
