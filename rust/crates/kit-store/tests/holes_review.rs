//! The review findings on the share 1 fixes: each input that got through, and that ordinary use still passes.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::agent_reconcile::{reconcile_agents, Reconcile};
use kit_store::git_state::web_url;
use kit_store::questions::orphan_shells::subagent_orphans;
use kit_store::{registry, subagent_transcript};
use serde_json::json;

struct Fixture(String);

impl Fixture {
    fn new(name: &str) -> Fixture {
        let temp = jspath::realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
        let dir = join(&[&temp, &format!("kit-store-review-{name}-{}", std::process::id())]);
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
fn a_slash_ends_the_user_part_of_an_address() {
    let same = Some("https://github.com/owner/engine".to_string());
    assert_ne!(web_url("https://evil.example/x@github.com/owner/engine"), same);
    assert_ne!(web_url("ssh://evil.example/x@github.com/owner/engine"), same);
    for refused in [
        "https://evil.example?@github.com/owner/engine",
        "https://evil.example#@github.com/owner/engine",
        r"https://evil.example\@github.com/owner/engine",
        "ssh://evil.example?@github.com/owner/engine",
        "ssh://evil.example#@github.com/owner/engine",
        "https://github.com/owner/engine?ref=x",
        "https://github.com/owner/engine#x",
    ] {
        assert_eq!(web_url(refused), None, "{refused}");
    }
    assert_eq!(web_url("git@github.com:owner/engine.git"), same);
    assert_eq!(web_url("ssh://git@host.example:2222/owner/engine"), Some("https://host.example:2222/owner/engine".into()));
    assert_eq!(web_url("https://token@github.com/owner/engine.git"), same);
    assert_eq!(web_url("ssh://git@github.com/owner/engine"), same);
}

#[cfg(windows)]
#[test]
fn a_transcript_named_in_short_form_is_still_read() {
    use std::os::windows::process::CommandExt;
    let dir = Fixture::new("short form of a long name");
    let env = Env::from_pairs([("CLAUDE_HOME", dir.path("home").as_str())]);
    let dirs = subagent_transcript::claude_home(&env);
    let long = dir.put("home/projects/a long project name/agent transcript.jsonl", "x");
    let asked = std::process::Command::new("cmd").raw_arg(format!("/d /c for %I in (\"{long}\") do @echo %~sI")).output().unwrap();
    let short = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    assert_eq!(subagent_transcript::checked_output(&long, &dirs), Some(long.as_str()));
    if short == long {
        eprintln!("NOT EXERCISED: this volume keeps no short names");
        return;
    }
    assert_eq!(subagent_transcript::checked_output(&short, &dirs), Some(short.as_str()), "{short}");
}

#[test]
fn a_payload_transcript_is_read_only_where_agent_output_lives() {
    let dir = Fixture::new("payload");
    let env = Env::from_pairs([("CLAUDE_HOME", dir.path("home").as_str()), ("CLAUDE_CONFIG_DIR", dir.path("config").as_str()), ("TEMP", dir.path("temp").as_str())]);
    let dirs = subagent_transcript::claude_home(&env);
    for inside in ["home/projects/p/a.jsonl", "config/projects/p/a.jsonl", "temp/claude/p/a.output"] {
        let path = dir.put(inside, "x");
        assert_eq!(subagent_transcript::checked_output(&path, &dirs), Some(path.as_str()), "{inside}");
    }
    let outside = dir.put("elsewhere/a.jsonl", "x");
    for refused in [outside.as_str(), r"\\host\share\a.jsonl", "//host/share/a.jsonl", r"\??\UNC\host\share\a.jsonl", r"\\?\C:\a.jsonl", "a.jsonl", ""] {
        assert_eq!(subagent_transcript::checked_output(refused, &dirs), None, "{refused}");
    }
    let payload = json!({ "agent_transcript_path": r"\\host\share\a.jsonl" });
    assert!(subagent_orphans(&payload, &dir.0, 0, &env).is_empty());
}

#[test]
fn git_is_run_on_the_path_that_was_approved() {
    let dir = Fixture::new("approved");
    let env = Env::from_pairs([("CLAUDE_HOME", dir.path("home").as_str())]);
    let dirs = subagent_transcript::claude_home(&env);
    let output = dir.put("home/projects/p/s/subagents/agent-data.jsonl", "{}\n");
    let data = dir.path("data");
    let root = dir.path("repo");
    for folder in [&data, &root] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let dotted = format!("{root}/../data");
    let machine = registry::Registry { data_root: data.clone().into(), ..registry::Registry::default() };
    let row = json!({ "id": "data", "status": "in-flight", "ts": "2020-01-01T00:00:00Z", "outputFile": output, "targetRoot": dotted });
    let asked = std::cell::RefCell::new(Vec::new());
    let released = std::cell::RefCell::new(Vec::new());
    reconcile_agents(
        &[row],
        &mut Reconcile {
            root: &root,
            now_ms: kit_base::Clock::system().now_ms + 3_600_000,
            utc_offset_secs: 0,
            claude_home: &dirs,
            registry: &machine,
            update: &mut |_, _, _| {},
            wip_of: &|repo, _| {
                asked.borrow_mut().push(repo.to_string());
                Vec::new()
            },
            release: &|_, trees| released.borrow_mut().extend_from_slice(trees),
            env: &env,
        },
    );
    assert_eq!(*asked.borrow(), [data.clone()], "the data repo is a checkout, asked about by its resolved path");
    assert_eq!(*released.borrow(), [root, data]);
}
