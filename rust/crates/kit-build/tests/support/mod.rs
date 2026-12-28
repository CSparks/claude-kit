//! A machine of a test's own: a slot folder, a budget file and a state folder nobody else reads.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use kit_base::Env;

static NEXT: AtomicU32 = AtomicU32::new(0);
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

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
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
