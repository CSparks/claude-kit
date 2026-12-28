//! A machine of a test's own: a slot folder, a budget file and a state folder nobody else reads.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::{Clock, Env};
use kit_broker::lock::hostname;
use kit_broker::slots::build_log::LOG_DIR;
use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);
pub const GAME_LIB: &str = "pub fn one() -> u32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn one_is_one() {\n        assert_eq!(super::one(), 1);\n    }\n\n    #[test]\n    #[ignore]\n    fn two_is_one() {\n        assert_eq!(super::one(), 2);\n    }\n}\n";
/// Ends a test that waits for what never comes.
pub const PATIENCE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(20);

pub struct Fixture {
    pub root: PathBuf,
    /// The environment builds of this machine run in.
    pub env: Env,
}

impl Fixture {
    /// A machine whose builds share `budget` cores.
    pub fn new(name: &str, budget: u32) -> Fixture {
        const RESERVED: u32 = 2;
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("kit-build-{name}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(root.join("slots").join("queue")).expect("fixture folder");
        let mut env = Env::from_process();
        let inherited: Vec<String> = env.iter().map(|(name, _)| name.to_string()).filter(|name| name.starts_with("CLAUDE_KIT_") || name.starts_with("CARGO")).collect();
        for name in inherited.iter().filter(|name| !["CARGO_HOME"].contains(&name.as_str())) {
            env.remove(name);
        }
        let mut fixture = Fixture { root, env };
        fixture.write("budget.json", "{}");
        for (name, value) in [
            ("CLAUDE_KIT_BUILD_SLOT_DIR", fixture.path("slots")),
            ("CLAUDE_KIT_BUILD_BUDGET_FILE", fixture.path("budget.json")),
            ("CLAUDE_KIT_REAP_STAMP_DIR", fixture.path("state")),
            ("CLAUDE_KIT_PHYSICAL_CORES", (budget + RESERVED).to_string()),
            ("CLAUDE_KIT_GAME_RUNNING", "0".to_string()),
            ("CLAUDE_KIT_COMMIT_FREE_BYTES", "1000000000000000".to_string()),
        ] {
            fixture.env.set(name, &value);
        }
        fixture
    }

    pub fn path(&self, rel: &str) -> String {
        rel.split('/').fold(self.root.clone(), |dir, part| dir.join(part)).to_string_lossy().into_owned()
    }

    pub fn write(&self, rel: &str, text: &str) -> String {
        let path = self.path(rel);
        std::fs::create_dir_all(Path::new(&path).parent().expect("parent")).expect("fixture folder");
        std::fs::write(&path, text).expect("fixture file");
        path
    }

    /// A crate `game` with a library, two test files and a program that exits with 7; its folder.
    pub fn game(&self) -> String {
        self.write("game/Cargo.toml", "[package]\nname = \"game\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n");
        self.write("game/src/lib.rs", GAME_LIB);
        self.write("game/src/main.rs", "fn main() {\n    println!(\"played {}\", game::one());\n    std::process::exit(7);\n}\n");
        self.write("game/tests/aim.rs", "#[test]\nfn aims() {\n    assert_eq!(game::one(), 1);\n}\n");
        self.write("game/tests/kick.rs", "#[test]\nfn kicks() {\n    assert_eq!(game::one(), 1);\n}\n");
        self.path("game")
    }

    /// The build runner of this crate, given one cargo call in `cwd`.
    pub fn rust(&self, cwd: &str, args: &[&str]) -> Command {
        let mut run = Command::new(env!("CARGO_BIN_EXE_kit-build"));
        run.args(["--kit", &kit_root(), "cargo"]).args(args).current_dir(cwd).env_clear().envs(self.env.iter());
        run
    }

    /// The reader of the build log.
    pub fn reader(&self, args: &[&str]) -> Command {
        let mut run = Command::new(env!("CARGO_BIN_EXE_kit-build"));
        run.arg("log").args(args).env_clear().envs(self.env.iter());
        run
    }

    /// The Node runner, which reads from the budget file whether to carry the call out itself.
    pub fn node(&self, cwd: &str, args: &[&str]) -> Command {
        let mut run = Command::new("node");
        run.arg(Path::new(&kit_root()).join("scripts/broker/build-run.mjs")).arg("cargo").args(args).current_dir(cwd).env_clear().envs(self.env.iter());
        run.env("CLAUDE_KIT_BUILD_PROGRAM", env!("CARGO_BIN_EXE_kit-build"));
        run
    }

    /// The lines of the build log.
    pub fn log(&self) -> Vec<Value> {
        let days = self.names_in("state/build-log");
        let text: String = days.iter().map(|day| std::fs::read_to_string(self.path(&format!("state/build-log/{day}"))).unwrap()).collect();
        text.lines().map(|line| serde_json::from_str(line).expect("a JSON line")).collect()
    }

    /// A hold of this test's own process, which keeps `cores` and, when it names one, a folder.
    pub fn hold(&self, name: &str, cores: u32, folder: &str) -> String {
        let hold = json!({
            "pid": std::process::id(), "host": hostname(), "jobs": cores, "label": "the test", "cwd": "D:/fixture",
            "ts": iso_string(Clock::system().now_ms), "targetDir": folder, "scope": [], "writer": "test|"
        });
        self.write(&format!("slots/slot-{name}"), &hold.to_string())
    }

    pub fn names_in(&self, rel: &str) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(self.path(rel)).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    pub fn tickets(&self) -> Vec<String> {
        self.names_in("slots/queue")
    }

    pub fn holds(&self) -> Vec<String> {
        self.names_in("slots").into_iter().filter(|name| name.starts_with("slot-")).collect()
    }
}

/// The lines of the machine's own build log that name `folder`.
pub fn live_log_lines(folder: &str) -> usize {
    let state = jspath::join(Style::native(), &[&Env::from_process().home_dir(), ".claude", "claude-kit-state", LOG_DIR]);
    let days = std::fs::read_dir(state).into_iter().flatten().flatten();
    days.map(|day| String::from_utf8_lossy(&std::fs::read(day.path()).unwrap_or_default()).lines().filter(|line| line.contains(folder)).count()).sum()
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let folder = self.root.file_name().expect("a name").to_string_lossy().into_owned();
        let _ = std::fs::remove_dir_all(&self.root);
        if !std::thread::panicking() {
            assert_eq!(live_log_lines(&folder), 0, "a test wrote to the machine's own build log");
        }
    }
}

/// Waits until `seen`, and fails the test naming `what` when it never is.
pub fn until(what: &str, mut seen: impl FnMut() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !seen() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(POLL);
    }
}

pub fn kit_root() -> String {
    kit_base::jspath::resolve(kit_base::jspath::Style::native(), env!("CARGO_MANIFEST_DIR"), &["../../.."])
}
