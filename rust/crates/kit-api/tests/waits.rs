//! `builds --wait <file>` against holds and queued builds the test writes, in a build queue of its own.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use kit_base::iso_time::iso_string;
use serde_json::{json, Value};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const EDITOR: &str = "S1|editor";
const BUILDER: &str = "S1|builder";

struct Queue {
    root: PathBuf,
    crate_dir: String,
}

fn iso(ago: Duration) -> String {
    let at = (SystemTime::now() - ago).duration_since(SystemTime::UNIX_EPOCH).expect("a time").as_millis();
    iso_string(at as i64)
}

fn host() -> String {
    let said = Command::new("hostname").output().expect("hostname").stdout;
    String::from_utf8_lossy(&said).trim().to_string()
}

impl Queue {
    fn new(name: &str) -> Queue {
        let root = std::env::temp_dir().join(format!("kit waits {name} {}", std::process::id()));
        let crate_dir = root.join("tree").join("crates").join("a");
        std::fs::create_dir_all(crate_dir.join("src")).expect("folder");
        std::fs::create_dir_all(root.join("slots").join("queue")).expect("folder");
        std::fs::write(crate_dir.join("src").join("lib.rs"), "pub fn a() {}\n").expect("a file");
        Queue { crate_dir: crate_dir.to_string_lossy().into_owned(), root }
    }

    /// A record of a build of process `pid` that asked a minute ago, `extra` over it, at `place` in the slot folder.
    fn build(&self, place: &str, pid: u32, extra: Value) {
        let (dir, cores) = (&self.crate_dir, 1);
        let mut record = json!({ "pid": pid, "host": host(), "label": format!("{dir}: cargo test -p a"), "cwd": dir, "jobs": cores, "ts": iso(Duration::from_secs(60)), "scope": [dir], "writer": BUILDER, "phase": "compiling", "targetDir": "/t/a" });
        for (key, value) in extra.as_object().expect("fields") {
            record[key] = value.clone();
        }
        std::fs::write(self.root.join("slots").join(place), record.to_string()).expect("a record");
    }

    fn wait(&self, seconds: &str) -> (String, Option<i32>) {
        let mut command = Command::new(PROGRAM);
        command.args(["builds", "--wait"]).arg(PathBuf::from(&self.crate_dir).join("src").join("lib.rs")).args(["--poll", "100", "--timeout", seconds]);
        command.current_dir(&self.root).env("CLAUDE_KIT_BUILD_SLOT_DIR", self.root.join("slots")).env("CLAUDE_KIT_BUILD_WRITER", EDITOR);
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_SESSION_ID");
        let said = command.output().expect("started");
        (String::from_utf8_lossy(&said.stdout).into_owned() + &String::from_utf8_lossy(&said.stderr), said.status.code())
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sleeper(seconds: &str) -> Child {
    let program = if cfg!(windows) { "ping" } else { "sleep" };
    let args = if cfg!(windows) { vec!["-n", seconds, "127.0.0.1"] } else { vec![seconds] };
    Command::new(program).args(args).stdout(Stdio::null()).spawn().expect("a process")
}

#[test]
fn a_file_no_build_compiles_is_free_at_once() {
    let queue = Queue::new("free");
    let own = std::process::id();
    let beside = format!("{}b", queue.crate_dir);
    for (pid, extra) in [(u32::MAX - 3, json!({})), (own, json!({ "phase": "running" })), (own, json!({ "scope": [beside] }))] {
        queue.build("slot-1", pid, extra.clone());
        let (said, code) = queue.wait("30");
        assert!(code == Some(0) && said.contains("the edit passes now"), "{extra}: {said}");
    }
}

#[test]
fn a_wait_ends_when_the_build_does() {
    let queue = Queue::new("ends");
    let mut build = sleeper("4");
    queue.build("slot-1", build.id(), json!({}));
    let ending = std::thread::spawn(move || build.wait());
    let (said, code) = queue.wait("60");
    ending.join().expect("joined").expect("ended");
    assert!(code == Some(0) && said.contains("stopped compiling after 6") && said.contains(BUILDER) && said.contains("is free after waiting"), "{said}");
}

#[test]
fn at_the_cap_the_holder_and_every_crate_it_compiles_are_named() {
    let queue = Queue::new("cap");
    let via = json!({ (queue.crate_dir.as_str()): "a", (format!("{}b", queue.crate_dir)): "a -> b" });
    queue.build("slot-1", std::process::id(), json!({ "scopeVia": via }));
    let (said, code) = queue.wait("1");
    assert_eq!(code, Some(2), "{said}");
    for part in [&format!("pid {}", std::process::id()), BUILDER, "cargo test -p a", "still compiling after 6", "crates that build compiles: a, b. Send no edit"] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

#[test]
fn a_build_that_asked_first_and_can_start_goes_first() {
    let own = std::process::id();
    let later = iso(Duration::ZERO).replacen("20", "21", 1);
    for (name, extra, goes_first) in [("first", json!({}), true), ("own", json!({ "writer": EDITOR }), false), ("later", json!({ "ts": later }), false)] {
        let queue = Queue::new(name);
        queue.build(&format!("queue/{own}-1"), own, extra);
        let (said, code) = queue.wait("1");
        assert_eq!((code, said.contains("queued before this wait, which starts first")), (Some(if goes_first { 2 } else { 0 }), goes_first), "{name}: {said}");
    }
}
