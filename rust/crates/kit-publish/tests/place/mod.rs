//! A checkout, a runtime folder and a home of a test's own. Nothing here reads or writes the ones of this machine.

#![allow(dead_code, reason = "each test program uses a part")]

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use hook_core::testing::TempDir;
use kit_base::{jspath, Clock, Env};
use kit_store::command::{Answer, Call};

pub const PUBLISH: &str = "publish:runtime";
pub const BACK: &str = "publish:back";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Past the time a young copy is kept for.
const OLD_DAYS: u32 = 10;

pub struct Place {
    pub dir: TempDir,
    pub env: Env,
}

/// The names in a folder, sorted.
pub fn names(folder: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Sets when a folder last changed to `days` days ago.
pub fn age(folder: &str, days: u32) {
    let mut open = fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const WRITE_ATTRIBUTES: u32 = 0x100;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        open.access_mode(WRITE_ATTRIBUTES).custom_flags(BACKUP_SEMANTICS);
    }
    open.open(folder).unwrap().set_modified(SystemTime::now() - DAY * days).unwrap();
}

impl Place {
    pub fn new(label: &str) -> Place {
        let dir = TempDir::new(label);
        let mut env = Env::from_process();
        for (name, folder) in [("CLAUDE_KIT_RUNTIME", "own runtime"), ("CLAUDE_HOME", "home/.claude"), ("CLAUDE_KIT_HOOK_SERVICE_DIR", "service"), ("HOME", "home"), ("USERPROFILE", "home")] {
            env.set(name, &dir.path(folder));
        }
        env.set("CLAUDE_KIT_REGISTRY", &dir.path("registry.json"));
        env.remove("npm_lifecycle_event");
        fs::create_dir_all(dir.path("home/.claude")).unwrap();
        dir.write("registry.json", "{}");
        dir.write("kit/scripts/lib.txt", "one\n");
        let place = Place { dir, env };
        place.git(&["init", "-q", "-b", "main"]);
        place
    }

    pub fn repo(&self) -> String {
        self.dir.path("kit")
    }

    pub fn runtime(&self) -> String {
        self.dir.path("runtime")
    }

    pub fn copy(&self, sha: &str) -> String {
        self.dir.path(&format!("runtime/{sha}"))
    }

    pub fn write(&self, file: &str, text: &str) {
        self.dir.write(&format!("kit/{file}"), text);
    }

    pub fn git(&self, args: &[&str]) -> String {
        let own = ["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"];
        let ran = Command::new("git").args(own).args(args).current_dir(self.repo()).output().unwrap();
        assert!(ran.status.success(), "{args:?}: {}", String::from_utf8_lossy(&ran.stderr));
        String::from_utf8_lossy(&ran.stdout).trim().to_string()
    }

    /// Commits the whole checkout with one more change in it, and gives the short sha.
    pub fn commit(&self) -> String {
        let count = names(&self.dir.path("kit/turns")).len();
        self.write(&format!("turns/{count}.txt"), "x\n");
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "turn"]);
        self.git(&["rev-parse", "--short", "HEAD"])
    }

    pub fn call_as(&self, script: Option<&str>, args: &[&str]) -> Answer {
        self.run(script, &[&["--repo", &self.repo()], args].concat())
    }

    /// The publisher with no checkout named but in `args`.
    pub fn run(&self, script: Option<&str>, args: &[&str]) -> Answer {
        let mut env = self.env.clone();
        if let Some(script) = script {
            env.set("npm_lifecycle_event", script);
        }
        let mut words = vec!["--runtime".to_string(), self.runtime()];
        words.extend(args.iter().map(|word| word.to_string()));
        kit_publish::run(&Call::new(words, self.repo(), env, String::new(), Clock::system().now_ms)).unwrap()
    }

    pub fn publish(&self, args: &[&str]) -> Answer {
        self.call_as(Some(PUBLISH), args)
    }

    pub fn back(&self) -> Answer {
        self.call_as(Some(BACK), &["--back"])
    }

    /// Commits and publishes, and gives the sha.
    pub fn published(&self) -> String {
        let sha = self.commit();
        let answer = self.publish(&[]);
        assert_eq!(answer.code, 0, "{}", answer.stderr);
        assert_eq!(self.current(), sha);
        sha
    }

    /// Publishes that many commits, the oldest first, each copy past the age at which it is kept for that alone.
    pub fn old_copies(&self, count: u32) -> Vec<String> {
        let copies: Vec<String> = (0..count).map(|_| self.published()).collect();
        for (at, sha) in copies.iter().enumerate() {
            age(&self.copy(sha), OLD_DAYS + count - u32::try_from(at).unwrap());
        }
        copies
    }

    /// The name of the copy `current` leads to.
    pub fn current(&self) -> String {
        let real = jspath::realpath(&self.dir.path("runtime/current")).unwrap_or_default();
        jspath::basename(jspath::Style::native(), &real).to_string()
    }

    pub fn previous(&self) -> String {
        fs::read_to_string(self.dir.path("runtime/previous")).unwrap_or_default()
    }
}

/// A program that runs until it is let go.
pub struct Running(Child);

impl Running {
    /// `program` with `args`, which does nothing for a minute.
    pub fn start(program: impl AsRef<Path>, args: &[&str]) -> Running {
        let child = Command::new(program.as_ref()).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        Running(child)
    }

    pub fn pid(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A program of the system that waits for its input to end, whatever its name and place are.
pub fn waiting_program() -> String {
    if cfg!(windows) { format!(r"{}\System32\sort.exe", std::env::var("SystemRoot").unwrap()) } else { "/bin/cat".to_string() }
}
