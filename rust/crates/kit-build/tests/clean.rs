//! `cargo clean` through the runner is refused while another live session or writer uses the folder. Every folder here is the
//! test's own, and whether it was cleaned is seen by a file in it.
#![cfg(windows)]

mod support;

use std::path::Path;
use std::process::Command;

use kit_base::{Clock, Env};
use kit_broker::lock::hostname;
use kit_broker::slots::iso_time::iso_string;
use kit_store::checkout_holder::{Beat, Claim, Holders};
use serde_json::{json, Value};
use support::Fixture;

const ME: &str = "session-me|agent-me";
const OTHER: &str = "session-other|";
const MARK: &str = "debug/built.txt";

struct Machine {
    at: Fixture,
    game: String,
}

impl Machine {
    /// A checkout `game` whose target folder is there, and no writer.
    fn new(name: &str) -> Machine {
        let mut at = Fixture::new(name, 4);
        let made = at.game();
        std::fs::create_dir_all(at.path("holders")).unwrap();
        at.env.set("CLAUDE_KIT_HOLDERS_DIR", &at.path("holders"));
        at.env.set("CLAUDE_KIT_BUILD_WRITER", ME);
        at.env.remove("CLAUDE_CODE_SESSION_ID");
        let game = kit_base::jspath::realpath(&made).unwrap();
        init(&game);
        Machine { at, game }
    }

    fn holders(&self) -> Holders {
        Holders { dir: self.at.path("holders") }
    }

    fn tree(&self, dir: &str) -> String {
        kit_base::paths::git_root(dir, &self.at.env)
    }

    fn holder(&self, session: &str, dir: &str) {
        self.holders().beat(&Beat { tree: &self.tree(dir), session, label: "main thread", now_ms: now_ms(), ..Beat::default() });
    }

    fn claim(&self, session: &str, agent: &str) {
        self.holders().claim_file(&Claim { tree: &self.tree(&self.game), session, agent, rel: "src/lib.rs", now_ms: now_ms(), ..Claim::default() });
    }

    /// A build of `writer` that holds a core, with `more` on its record.
    fn build(&self, writer: &str, more: &Value) {
        let mut hold = json!({ "pid": std::process::id(), "host": hostname(), "jobs": 1, "label": "cargo test -p x", "ts": iso_string(now_ms()), "writer": writer });
        hold.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.at.write("slots/slot-other", &hold.to_string());
    }

    /// Runs one clean ahead of which `folder` holds a built file: whether that file went, and what was said.
    fn clean(&self, folder: &str, args: &[&str], change: impl Fn(&mut Env)) -> (bool, String) {
        let mark = Path::new(folder).join(MARK);
        std::fs::create_dir_all(mark.parent().unwrap()).unwrap();
        std::fs::write(&mark, "built").unwrap();
        let mut env = self.at.env.clone();
        change(&mut env);
        let ran = self.at.rust(&self.game, args).env_clear().envs(env.iter()).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        let gone = !mark.exists();
        assert_eq!(ran.status.code(), Some(if gone { 0 } else { 64 }), "{args:?}: {said}");
        assert!(gone || (said.contains("NOT CLEANED") && said.contains("private CARGO_TARGET_DIR")), "{said}");
        (gone, said)
    }

    fn own(&self) -> String {
        Path::new(&self.game).join("target").to_string_lossy().into_owned()
    }

    fn cleans(&self) -> (bool, String) {
        self.clean(&self.own(), &["clean"], |_| {})
    }
}

fn now_ms() -> i64 {
    Clock::system().now_ms
}

fn init(dir: &str) {
    assert!(Command::new("git").args(["init", "-q", dir]).status().unwrap().success());
}

#[test]
fn with_nobody_else_live_a_clean_runs() {
    let m = Machine::new("clean-alone");
    m.holder("session-me", &m.game);
    m.claim("session-me", "agent-me");
    m.build(ME, &json!({ "cwd": m.game }));
    assert!(m.cleans().0);
}

#[test]
fn another_session_refuses_every_form_and_a_dry_run_passes() {
    let m = Machine::new("clean-session");
    m.holder("session-other", &m.game);
    for args in [&["clean"][..], &["clean", "-p", "game"], &["clean", "--release"], &["clean", "--target-dir", "target"], &["-q", "clean"]] {
        let (gone, said) = m.clean(&m.own(), args, |_| {});
        assert!(!gone && said.contains("main thread of session session-other"), "{args:?}: {said}");
    }
    let held = m.at.rust(&m.game, &["clean"]).env("CLAUDE_KIT_BUILD_HELD", "1").output().unwrap();
    assert_eq!(held.status.code(), Some(64), "a program of a build that holds cores is asked too");
    assert!(m.at.rust(&m.game, &["clean", "--dry-run"]).output().unwrap().status.success());
}

#[test]
fn another_agent_of_the_same_session_and_a_test_run_of_another_writer_refuse_it() {
    let m = Machine::new("clean-peer");
    m.claim("session-me", "agent-peer");
    let (gone, said) = m.cleans();
    assert!(!gone && said.contains("agent agent-peer of session session-me"), "{said}");
    let m = Machine::new("clean-tests");
    m.build(OTHER, &json!({ "cwd": m.game }));
    let (gone, said) = m.cleans();
    assert!(!gone && said.contains("session-other, running pid ") && said.contains("\"cargo test -p x\""), "{said}");
}

#[test]
fn a_folder_outside_the_checkout_is_cleaned_unless_a_running_build_records_it() {
    let m = Machine::new("clean-outside");
    let outside = m.at.path("private-target");
    m.holder("session-other", &m.game);
    assert!(m.clean(&outside, &["clean", "--target-dir", &outside], |_| {}).0);
    let by_env = |env: &mut Env| env.set("CARGO_TARGET_DIR", &outside);
    assert!(m.clean(&outside, &["clean"], by_env).0);
    m.build(OTHER, &json!({ "cwd": m.at.path("."), "targetDir": outside }));
    let (gone, said) = m.clean(&outside, &["clean"], by_env);
    assert!(!gone && said.contains("session-other, running pid"), "{said}");
}

#[test]
fn a_build_elsewhere_with_a_folder_of_its_own_is_no_user() {
    let m = Machine::new("clean-elsewhere");
    m.build(OTHER, &json!({ "cwd": m.at.path("."), "targetDir": m.at.path("private-target") }));
    assert!(m.cleans().0);
}

#[test]
fn a_folder_cargos_settings_put_outside_is_guarded_by_the_checkouts_writers_and_the_builds_on_it() {
    let set = |m: &Machine| {
        let outside = m.at.path("private-target");
        m.at.write("game/.cargo/config.toml", &format!("[build]\ntarget-dir = '{outside}'\n"));
        outside
    };
    let m = Machine::new("clean-configured");
    let outside = set(&m);
    m.holder("session-other", &m.game);
    let (gone, said) = m.clean(&outside, &["clean"], |_| {});
    assert!(!gone && said.contains("session-other, writing in"), "{said}");
    let m = Machine::new("clean-configured-build");
    let outside = set(&m);
    m.build(OTHER, &json!({ "cwd": m.at.path("."), "targetDir": outside }));
    let (gone, said) = m.clean(&outside, &["clean"], |_| {});
    assert!(!gone && said.contains("session-other, running pid"), "{said}");
}

#[test]
fn a_writer_in_a_submodule_refuses_the_clean_of_the_workspace() {
    let m = Machine::new("clean-submodule");
    let sub = m.at.path("game/a framework");
    init(&sub);
    m.at.write("game/.gitmodules", "[submodule \"framework\"]\n\tpath = a framework\n");
    m.holder("session-other", &sub);
    let (gone, said) = m.cleans();
    assert!(!gone && said.contains("session-other"), "{said}");
}

#[test]
fn a_detached_run_refuses_it_until_it_ended_or_is_past_twice_its_limit() {
    const LIMIT_S: i64 = 600;
    let m = Machine::new("clean-runs");
    let run = |id: &str, status: &str, age_s: i64| {
        let record = json!({ "id": id, "status": status, "writer": OTHER, "command": "probe.exe", "limitS": LIMIT_S, "startedAt": iso_string(now_ms() - age_s * 1000) });
        m.at.write(&format!("game/target/broker/runs/{id}.json"), &record.to_string());
    };
    run("run-ended", "ended", 1);
    run("run-stale", "running", 2 * LIMIT_S + 1);
    assert!(m.cleans().0);
    run("run-live", "running", 1);
    let (gone, said) = m.cleans();
    assert!(!gone && said.contains("session-other, with run run-live in progress: probe.exe"), "{said}");
}

#[test]
fn records_that_cannot_be_read_refuse_it() {
    let m = Machine::new("clean-unread");
    std::fs::remove_dir_all(m.at.path("holders")).unwrap();
    let (gone, said) = m.cleans();
    assert!(!gone && said.contains("Cannot tell whether another session is using this folder"), "{said}");
}

#[test]
fn a_session_nobody_can_name_is_refused_by_any_live_writer() {
    let m = Machine::new("clean-unnamed");
    let unnamed = |env: &mut Env| env.remove("CLAUDE_KIT_BUILD_WRITER");
    assert!(m.clean(&m.own(), &["clean"], unnamed).0);
    m.holder("session-other", &m.game);
    let (gone, said) = m.clean(&m.own(), &["clean"], unnamed);
    assert!(!gone && said.contains("session-other"), "{said}");
}
