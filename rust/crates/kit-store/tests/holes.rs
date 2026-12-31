//! The deliberate differences of share 1 (differences.json): each input that got through, and that ordinary use of the
//! same shape still passes.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::agent_reconcile::{reconcile_agents, transcript_verdict, Reconcile};
use kit_store::checkout_holder::{Beat, Claim, Holders};
use kit_store::exclusions::path_excluded;
use kit_store::write_policy::{forbidden_by, load_write_policy, Forbidden};
use kit_store::{framework_store, git_state, registry, subagent_transcript};
use serde_json::{json, Value};

struct Fixture(String);

impl Fixture {
    fn new(name: &str) -> Fixture {
        let temp = jspath::realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
        let dir = join(&[&temp, &format!("kit-store-holes-{name}-{}", std::process::id())]);
        std::fs::create_dir_all(&dir).unwrap();
        Fixture(dir)
    }

    fn path(&self, rel: &str) -> String {
        join(&[&self.0, rel])
    }

    fn put(&self, rel: &str, text: &str) -> String {
        let path = self.path(rel);
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

#[test]
fn a_dotted_path_is_judged_where_it_lands() {
    let repo = Fixture::new("policy");
    repo.put(".claude-kit-ignore.yaml", "c:\n  - docs/**\n");
    repo.put("docs/keep.md", "x");
    let policy = [Forbidden { glob: "src/**".into(), reason: String::new() }];
    assert!(forbidden_by(&policy, &repo.0, "docs/../src/a.ts").is_some());
    assert!(forbidden_by(&policy, &repo.0, "src/new/a.ts").is_some());
    assert!(forbidden_by(&policy, &repo.0, "docs/a.ts").is_none());
    assert!(forbidden_by(&policy, &repo.0, "src/../docs/a.ts").is_some(), "the name as given still counts, as in the JavaScript");
    assert_eq!(forbidden_by(&policy, &repo.0, "SRC/a.ts").is_some(), cfg!(any(windows, target_os = "macos")));
    assert!(!path_excluded(&repo.0, "c", "docs/../src/a.rs"));
    assert!(path_excluded(&repo.0, "c", "docs/keep.md"));
    assert!(path_excluded(&repo.0, "c", "docs/other/../keep.md"));
}

#[test]
fn a_shared_folder_name_is_not_the_project() {
    let dir = Fixture::new("framework");
    let origin = |url: &str| format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n");
    dir.put("game/engine/.git", "gitdir: ../.git/modules/engine\n");
    dir.put("engine/.git/config", &origin("https://github.com/owner/engine"));
    dir.put("engine/.ai/config.yml", "key: E\n");
    let registry_file = dir.put("registry.json", &json!({ "projects": { "engine": dir.path("engine") } }).to_string());
    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", registry_file.as_str())]);
    let owner = || framework_store::framework_store_root(&dir.path("game/engine"), Some(&dir.path("game")), &env);
    assert_eq!(owner(), Some(dir.path("engine")), "no origin keeps the present answer");
    dir.put("game/.git/modules/engine/config", &origin("git@github.com:owner/engine.git"));
    assert_eq!(owner(), Some(dir.path("engine")), "one repository under two spellings");
    dir.put("game/.git/modules/engine/config", &origin("https://github.com/someone/else.git"));
    assert_eq!(owner(), None);
}

#[test]
fn an_agent_row_reaches_only_where_agent_output_and_checkouts_are() {
    let dir = Fixture::new("rows");
    let home = dir.path("home");
    let env = Env::from_pairs([("CLAUDE_HOME", home.as_str()), ("TEMP", dir.path("temp").as_str()), ("TMPDIR", dir.path("temp").as_str())]);
    let dirs = subagent_transcript::claude_home(&env);
    let inside = dir.put("temp/claude/p/tasks/a.output", "x");
    let in_home = dir.put("home/projects/p/s/subagents/agent-a1.jsonl", "{}\n");
    let outside = dir.put("elsewhere/secret", "x");
    let paths = |id: &str, output: &str| subagent_transcript::transcript_paths(&json!({ "id": id, "outputFile": output }), &dirs);
    assert_eq!(paths("a1", &inside), [in_home.clone(), inside.clone()]);
    assert_eq!(paths("a1", &outside), [in_home.clone()]);
    assert_eq!(paths("a1", &dir.path("temp/claude/../../elsewhere/secret")), [in_home]);
    assert_eq!(paths("../x", r"\\host\share\a.output"), Vec::<String>::new());

    let root = dir.path("repo");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(dir.path("stranger")).unwrap();
    let row = |id: &str, target: &str| json!({ "id": id, "status": "in-flight", "ts": "2020-01-01T00:00:00Z", "outputFile": inside, "targetRoot": target });
    let rows = [row("own", &root), row("away", &dir.path("stranger")), row("a/b", &root)];
    let (mut released, mut asked) = (Vec::new(), Vec::new());
    let release = std::cell::RefCell::new(&mut released);
    let wip = std::cell::RefCell::new(&mut asked);
    let done = reconcile_agents(
        &rows,
        &mut Reconcile {
            root: &root,
            now_ms: kit_base::Clock::system().now_ms + 3_600_000,
            utc_offset_secs: 0,
            claude_home: &dirs,
            registry: &registry::Registry::default(),
            update: &mut |_, _, _| {},
            wip_of: &|repo, _| {
                wip.borrow_mut().push(repo.to_string());
                Vec::new()
            },
            release: &|id, trees| release.borrow_mut().push((id.to_string(), trees.to_vec())),
            env: &env,
        },
    );
    assert_eq!(done.len(), 2);
    assert!(done[0].get("wip").is_none(), "a clean tree lists nothing");
    assert!(done[1]["wip"][0].as_str().unwrap().starts_with("not checked"), "a tree not looked at does not read as clean");
    assert_eq!(asked, [root.clone()]);
    assert_eq!(released, [("own".to_string(), vec![root.clone()]), ("away".to_string(), vec![root])]);
}

#[test]
fn an_unreadable_policy_forbids_and_a_missing_one_does_not() {
    let dir = Fixture::new("unreadable");
    assert!(load_write_policy(&dir.0).is_empty());
    // A folder where the file belongs: there, and not readable.
    std::fs::create_dir_all(dir.path(".ai/config.yml")).unwrap();
    let policy = load_write_policy(&dir.0);
    assert!(forbidden_by(&policy, &dir.0, "a.rs").is_some());
    assert!(forbidden_by(&policy, &dir.0, "src/deep/a.rs").is_some());
}

#[test]
fn an_exclusion_keeps_working_when_the_folder_is_cased_otherwise() {
    let repo = Fixture::new("cased");
    repo.put(".claude-kit-ignore.yaml", "c:\n  - docs/**\n");
    repo.put("Docs/keep.md", "x");
    assert!(path_excluded(&repo.0, "c", "docs/keep.md"));
    assert!(!path_excluded(&repo.0, "c", "Docs/keep.md"), "the name as given stays case-sensitive, as in the JavaScript");
}

#[test]
fn git_answers_for_the_named_repository_whatever_git_dir_says() {
    let dir = Fixture::new("gitdir");
    for repo in ["mine", "other"] {
        std::fs::create_dir_all(dir.path(repo)).unwrap();
        assert!(std::process::Command::new("git").args(["init", "-q"]).current_dir(dir.path(repo)).status().unwrap().success());
        dir.put(&format!("{repo}/{repo}.txt"), "x");
    }
    let mut env = Env::from_process();
    env.set("GIT_DIR", &dir.path("other/.git"));
    env.set("GIT_WORK_TREE", &dir.path("other"));
    let dirty = git_state::wip_summary(&dir.path("mine"), &env).dirty.join("\n");
    assert!(dirty.contains("mine.txt") && !dirty.contains("other.txt"), "{dirty}");
}

/// Six gits, one after the other.
#[test]
fn a_fetch_runs_no_hook_the_repository_names() {
    let dir = Fixture::new("hooks-path");
    let git = |args: &[&str]| assert!(std::process::Command::new("git").args(args).current_dir(dir.path("mine")).status().unwrap().success(), "{args:?}");
    std::fs::create_dir_all(dir.path("mine")).unwrap();
    git(&["init", "-q"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "one"]);
    git(&["clone", "-q", "--bare", ".", "../origin.git"]);
    git(&["remote", "add", "origin", "../origin.git"]);
    let marker = dir.path("marker");
    let hook = dir.put("mine/hooks/reference-transaction", &format!("#!/bin/sh\necho ran > '{}'\n", marker.replace('\\', "/")));
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let _ = hook;
    git(&["config", "core.hooksPath", "hooks"]);
    git_state::fetch_repos(&[dir.path("mine")], 1, 30_000, &Env::from_process(), &dir.path("kit"));
    assert!(std::path::Path::new(&dir.path("mine")).join(".git/refs/remotes/origin").exists(), "it fetched");
    assert!(!std::path::Path::new(&marker).exists(), "the repository's hook ran");
}

/// The 8.3 spelling of a path, where the volume keeps one.
#[cfg(windows)]
fn short_name(path: &str) -> String {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("cmd").raw_arg(format!("/c for %I in (\"{path}\") do @echo %~sI")).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[cfg(windows)]
#[test]
fn a_short_spelled_output_path_is_still_agent_output() {
    let dir = Fixture::new("short-names");
    let long = dir.put("long temporary folder/claude/session/tasks/a1.output", "x");
    let env = Env::from_pairs([("CLAUDE_HOME", dir.path("home").as_str()), ("TEMP", dir.path("long temporary folder").as_str())]);
    let dirs = subagent_transcript::claude_home(&env);
    for output in [long.clone(), short_name(&long)] {
        let row = json!({ "id": "a1", "outputFile": output });
        assert_eq!(subagent_transcript::transcript_paths(&row, &dirs), [output]);
    }
}

#[test]
fn a_damaged_holder_entry_is_replaced() {
    let dir = Fixture::new("damaged");
    let holders = Holders { dir: dir.path("holders") };
    let claim = Claim { tree: "D:/one", session: "s", agent: "agent-aaaaaaaa", rel: "f", now_ms: 1, ..Claim::default() };
    holders.claim_file(&claim);
    for entry in walk(&dir.path("holders")) {
        std::fs::write(entry, "{ half").unwrap();
    }
    holders.claim_file(&claim);
    assert_eq!(holders.live_claimants("D:/one", 2, false).unwrap().len(), 1);
}

fn walk(dir: &str) -> Vec<String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
        let path = entry.path().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn only_a_real_limit_notice_at_the_end_kills_an_agent() {
    let dir = Fixture::new("limit");
    let env = Env::from_pairs([("CLAUDE_HOME", dir.path("home").as_str())]);
    let notice = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "rate_limit", "apiErrorStatus": 429,
        "message": { "role": "assistant", "content": [{ "type": "text", "text": "You've hit your session limit" }] } });
    let quoting = json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result",
        "content": format!("usage limit, 429, resets at 5pm: {notice}") }] }, "toolUseResult": { "originalFile": notice.to_string() } });
    let other_error = json!({ "type": "assistant", "isApiErrorMessage": true, "message": { "content": "API Error: the image could not be read" } });
    let verdict = |id: &str, entries: &[&Value]| {
        let lines: String = entries.iter().map(|entry| format!("{entry}\n")).collect();
        dir.put(&format!("home/projects/p/s/subagents/agent-{id}.jsonl"), &lines);
        // One reading of the folders lists the transcripts once.
        let dirs = subagent_transcript::claude_home(&env);
        transcript_verdict(&json!({ "id": id }), kit_base::Clock::system().now_ms, &dirs).map(|v| v.reason)
    };
    assert_eq!(verdict("quotes", &[&quoting]), None);
    assert_eq!(verdict("ended", &[&quoting, &notice]), Some("usage-limit"));
    assert_eq!(verdict("went-on", &[&notice, &quoting]), None);
    assert_eq!(verdict("another", &[&other_error]), None);
}

/// The registry lies in the Claude home, where a new file is slow to make: its writes leave nothing beside it.
#[test]
fn the_registry_writes_nothing_beside_itself() {
    let dir = Fixture::new("own-files");
    let holders = Holders { dir: dir.path("home/holders") };
    holders.beat(&Beat { tree: "D:/one", session: "s", agent: "agent-aaaaaaaa", now_ms: 1, ..Beat::default() });
    holders.claim_file(&Claim { tree: "D:/one", session: "s", agent: "agent-aaaaaaaa", rel: "f", now_ms: 1, ..Claim::default() });
    let beside: Vec<_> = std::fs::read_dir(dir.path("home")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(beside, ["holders"]);
    assert!(walk(&dir.path("home/holders")).iter().all(|file| !file.ends_with(".tmp")));
    assert_eq!(holders.agent_entries("agent-aa").len(), 2, "its own files are no entries");
}

#[test]
fn a_release_stays_in_its_checkouts() {
    let dir = Fixture::new("release");
    let holders = Holders { dir: dir.path("holders") };
    for tree in ["D:/one", "D:/two"] {
        holders.claim_file(&Claim { tree, session: "s", agent: "agent-aaaaaaaa", rel: "f", now_ms: 1, ..Claim::default() });
    }
    holders.release_agent_in("agent-aaaaaaaa", &["D:/one".to_string()]);
    assert!(holders.live_claimants("D:/one", 2, false).unwrap().is_empty());
    assert_eq!(holders.live_claimants("D:/two", 2, false).unwrap().len(), 1);
}

/// One message of a writer can give a file back and edit others, each a program of its own.
#[test]
fn a_claim_made_while_another_is_given_back_stands() {
    const ROUNDS: usize = 100;
    let dir = Fixture::new("release-race");
    let claim = |rel: &str| {
        let holders = Holders { dir: dir.path("holders") };
        holders.claim_file(&Claim { tree: "D:/one", session: "s", agent: "agent-aaaaaaaa", rel, now_ms: 1, ..Claim::default() });
        holders
    };
    std::thread::scope(|scope| {
        scope.spawn(|| (0..ROUNDS).for_each(|at| drop(claim(&format!("kept{at}")))));
        scope.spawn(|| {
            for at in 0..ROUNDS {
                let rel = format!("back{at}");
                assert!(claim(&rel).release_claim("D:/one", "s", "agent-aaaaaaaa", &rel), "{rel}");
            }
        });
    });
    let left = Holders { dir: dir.path("holders") }.live_claimants("D:/one", 2, false).unwrap();
    let files: Vec<&String> = left[0]["claims"].as_object().unwrap().keys().collect();
    assert!(files.len() == ROUNDS && files.iter().all(|file| file.starts_with("kept")), "{} left: {files:?}", files.len());
}

#[test]
fn an_ended_agent_loses_its_own_holds_and_claims_in_every_checkout_and_no_others() {
    let dir = Fixture::new("release-all");
    let holders = Holders { dir: dir.path("holders") };
    let (ended, live) = ("agent-aaaaaaaa", "agent-bbbbbbbb");
    for (tree, session, agent) in [("D:/one", "s1", ended), ("D:/two", "s1", ended), ("D:/one", "s2", live)] {
        holders.claim_file(&Claim { tree, session, agent, rel: "f", now_ms: 1, ..Claim::default() });
        holders.beat(&Beat { tree, session, agent, now_ms: 1, ..Beat::default() });
    }
    holders.beat(&Beat { tree: "D:/three", session: "old", agent: ended, now_ms: 1, ..Beat::default() });
    let old = walk(&dir.path("holders")).into_iter().find(|file| file.ends_with("old.json")).expect("the old hold");
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();

    holders.release_agent(ended);
    let left: Vec<String> = holders.agent_entries("agent-bb").iter().map(|e| e.kind.to_string()).collect();
    assert_eq!(left, ["hold", "claim"], "the live agent keeps both");
    assert_eq!(holders.agent_entries("agent-aa").len(), 1, "only the hold silent for a day is left");
    assert!(holders.live_holders("D:/three", kit_base::Clock::system().now_ms, true).unwrap().is_empty(), "and it binds nobody");
}

#[test]
fn a_project_name_is_one_folder_and_no_command() {
    let dir = Fixture::new("names");
    dir.put("data/x/config.yml", "key: X\n");
    dir.put("data/projects/ok/config.yml", "key: O\n");
    let mut reg = registry::Registry { data_root: dir.path("data").into(), ..registry::Registry::default() };
    assert_eq!(registry::project_ai_dir("../x", &reg), "");
    assert_eq!(registry::project_ai_dir("ok", &reg), dir.path("data/projects/ok"));
    let first = dir.path("first");
    let second = dir.path("second");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    reg.projects.insert("a$(x)".into(), Value::from(first));
    let file = dir.path("registry.json");
    registry::write_registry(&file, &reg).unwrap();
    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", file.as_str())]);
    let record = |name: &str, root: &str| registry::record_project(&registry::Record { registry: &file, name, repo_root: root, data_root: None, set_command: "set.mjs" }, &env);
    assert!(!record("a$(x)", &second).unwrap().contains("node \""));
    assert!(record("../x", &second).is_some());
    assert_eq!(record("plain", &second), None);
}
