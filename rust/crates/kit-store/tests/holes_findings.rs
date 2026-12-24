//! Findings in the finished shares: each input that got through, and that ordinary use still works.

use std::path::Path;
use std::process::Command;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::frameworks::block_once::{clear_sighting, first_sighting};
use kit_store::store_link::STORE_ROOTS_DIR;
use kit_store::tickets::agent_roster::{agents_path, record_agent, Row};
use serde_json::json;

struct Fixture(String);

impl Fixture {
    fn new(name: &str) -> Fixture {
        let temp = jspath::realpath(&std::env::temp_dir().to_string_lossy()).unwrap();
        let dir = join(&[&temp, &format!("kit-store-findings-{name}-{}", std::process::id())]);
        std::fs::create_dir_all(&dir).unwrap();
        Fixture(dir)
    }

    fn path(&self, rel: &str) -> String {
        join(&[&self.0, rel])
    }

    fn dir(&self, rel: &str) -> String {
        let path = self.path(rel);
        std::fs::create_dir_all(&path).unwrap();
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

fn link(target: &str, at: &str) {
    #[cfg(windows)]
    let made = Command::new("cmd").args(["/c", "mklink", "/J", at, target]).output().unwrap().status.success();
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(target, at).is_ok();
    assert!(made, "could not link {at} to {target}");
}

#[test]
fn the_roster_is_appended_only_to_the_project_store() {
    let dir = Fixture::new("roster");
    let (data, mount, foreign) = (dir.dir("data"), dir.dir("data/projects/proj"), dir.dir("foreign"));
    let (repo, stray, plain) = (dir.dir("proj"), dir.dir("stray"), dir.dir("plain"));
    let store_root = dir.dir(&format!("{STORE_ROOTS_DIR}/proj"));
    let registry_file = dir.path("registry.json");
    std::fs::write(&registry_file, json!({ "dataRoot": data, "projects": { "proj": repo } }).to_string()).unwrap();
    let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", registry_file.as_str()), ("CLAUDE_KIT_UNBOUNDED_AI", dir.path("unbounded/.ai").as_str())]);
    let row: Row = json!({ "id": "a1", "status": "in-flight" }).as_object().cloned().unwrap();
    let appended = |root: &str| {
        record_agent(root, &row, 0, None, &env);
        Path::new(&agents_path(root)).exists()
    };
    link(&foreign, &join(&[&stray, ".ai"]));
    assert!(!appended(&stray), "a link out of the project");
    assert!(appended(&plain), "a plain folder");
    link(&mount, &join(&[&repo, ".ai"]));
    assert!(appended(&repo), "the configured store");
    std::fs::remove_file(agents_path(&repo)).unwrap();
    link(&mount, &join(&[&store_root, ".ai"]));
    assert!(appended(&store_root), "the store root of that project");
    std::fs::remove_file(agents_path(&store_root)).unwrap();
    assert_eq!(std::fs::read_dir(&foreign).unwrap().count(), 0, "nothing went through the link");

    dir.dir("linked/.ai");
    let target = dir.path("foreign/victim");
    std::fs::write(&target, "kept").unwrap();
    let at = agents_path(&dir.path("linked"));
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&target, &at).is_ok();
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(&target, &at).is_ok();
    if !made {
        eprintln!("NOT EXERCISED: this account may not make a file link");
        return;
    }
    record_agent(&dir.path("linked"), &row, 0, None, &env);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "kept");
}

#[test]
fn a_record_in_the_shared_temp_folder_swallows_no_block() {
    let dir = Fixture::new("once");
    let (temp, home) = (dir.dir("temp"), dir.dir("home"));
    let env = Env::from_pairs([("TEMP", temp.as_str()), ("TMPDIR", temp.as_str()), ("HOME", home.as_str()), ("USERPROFILE", home.as_str())]);
    assert!(first_sighting("scope", "finding", &env));
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0, "no record sits in the shared folder");
    let state = join(&[&home, ".claude", "claude-kit-state", "block-once"]);
    let record = std::fs::read_dir(&state).unwrap().next().unwrap().unwrap().path();
    std::fs::rename(&record, Path::new(&temp).join(record.file_name().unwrap())).unwrap();
    assert!(first_sighting("scope", "finding", &env), "the planted record is not read");
    assert!(!first_sighting("scope", "finding", &env), "its own record is");
    clear_sighting("scope", &env);
    assert!(first_sighting("scope", "finding", &env));
}
