//! A machine of its own for a test of the built service: its folders, its services and a client.
#![allow(dead_code)]

use std::fs;
use std::io;
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use hook_core::testing::TempDir;
use hook_service::http::{self, TOKEN_HEADER};
use hook_service::lease::{Lease, Place};
use hook_service::proof::{self, NONCE_HEADER};
use kit_base::Env;
use serde_json::{json, Value};

pub const UNLABELLED: &str = "await agent('look', { effort: 1 });";
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_hook-service");
pub const WAIT: Duration = Duration::from_secs(20);
/// A state that has not come by then never comes: far above a start on a machine at full load.
const HANGS: Duration = Duration::from_secs(90);
const REFUSED: u16 = 403;

pub fn kit_root() -> String {
    kit_base::jspath::realpath(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).expect("the kit's folder")
}

/// One machine: its lease folder, a home and a repo. Every service started on it is ended with it.
pub struct Machine {
    pub dir: TempDir,
    pub children: Vec<Child>,
    settings: Vec<(&'static str, String)>,
}

impl Machine {
    pub fn new() -> Machine {
        let dir = TempDir::new("service");
        dir.write("repo/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        dir.write("registry.json", "{}\n");
        Machine { dir, children: Vec::new(), settings: vec![("KIT_HOOKS_CHECK_MS", "100".into()), ("KIT_HOOKS_CLAUDE_CHECK", "none".into()), ("KIT_HOOKS_LINGER_MS", "100".into()), ("KIT_HOOKS_SWAP_MS", "60000".into())] }
    }

    pub fn with(mut self, name: &'static str, value: &str) -> Machine {
        self.settings.push((name, value.to_string()));
        self
    }

    pub fn env(&self) -> Env {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_HOOK_SERVICE_DIR", &self.dir.path("lease"));
        env.set("CLAUDE_KIT_REGISTRY", &self.dir.path("registry.json"));
        env.set("CLAUDE_KIT_DB", &self.dir.path("db/kit.sqlite"));
        env.set("CLAUDE_KIT_BUG_STORE", &self.dir.path("bugs"));
        env.set("RG_UNATTENDED", "1");
        for (name, value) in &self.settings {
            env.set(name, value);
        }
        env
    }

    /// A published copy of the kit in the folder `below`: these programs, and what they need by a link to this checkout's.
    pub fn publish(&self, below: &str, programs: &[(&str, &[u8])]) -> String {
        let root = self.dir.path(below);
        fs::create_dir_all(format!("{root}/bin")).unwrap();
        for folder in ["scripts", "hooks", "docs"] {
            link(&format!("{}/{folder}", kit_root()), &format!("{root}/{folder}"));
        }
        for (name, bytes) in programs {
            fs::write(format!("{root}/bin/{name}"), bytes).unwrap();
        }
        root
    }

    pub fn place(&self) -> Place {
        Place::of(&self.env())
    }

    pub fn command(&self, root: &str) -> Command {
        let mut command = Command::new(PROGRAM);
        command.args(["--root", root]).env_clear().envs(self.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    pub fn start(&mut self, root: &str) -> Lease {
        let child = self.command(root).spawn().expect("the service starts");
        self.children.push(child);
        self.wait_for(|place| place.live())
    }

    pub fn wait_for<T>(&self, look: impl Fn(&Place) -> Option<T>) -> T {
        let (place, started) = (self.place(), Instant::now());
        loop {
            if let Some(found) = look(&place) {
                return found;
            }
            assert!(started.elapsed() < HANGS, "nothing in time: {}", self.told());
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// What the service's folder holds, and why no service answered.
    fn told(&self) -> String {
        let names: Vec<String> = fs::read_dir(self.dir.path("lease")).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        let read = |name: &str| fs::read_to_string(self.dir.path(&format!("lease/{name}"))).unwrap_or_default();
        format!("{names:?} {} {} {}", read("fallbacks.jsonl"), read("refused.json"), read("proved.json"))
    }

    /// The environment one session sends, its state folders its own.
    pub fn session(&self, name: &str) -> Value {
        json!({
            "CLAUDE_KIT_TURN_STATE": self.dir.path(&format!("{name}/state")),
            "CLAUDE_KIT_REAP_STAMP_DIR": self.dir.path(&format!("{name}/reap")),
            "CLAUDE_HOME": self.dir.path(&format!("{name}/home")),
            "CLAUDE_KIT_REGISTRY": self.dir.path("registry.json"),
        })
    }

    pub fn body(&self, session: &str, script: &str) -> String {
        let payload = json!({ "hook_event_name": "PreToolUse", "session_id": session, "tool_name": "Workflow", "tool_input": { "script": script } });
        json!({ "payload": payload, "env": self.session(session), "cwd": self.dir.path("repo") }).to_string()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        // A service that finds this lease and no door would start one.
        if let Some(door) = self.place().door() {
            self.place().remove_door(&door);
        }
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(lease) = self.place().read() {
            let _ = fs::write(self.dir.path("lease/off"), "");
            // A service whose test set its check to never still looks for its lease.
            let _ = fs::remove_file(self.dir.path("lease/service.json"));
            let started = Instant::now();
            while TcpStream::connect(("127.0.0.1", lease.port)).is_ok() && started.elapsed() < WAIT {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Ends a process of this test at once, as a crash does.
pub fn kill(process: u32) {
    kill_all(&[process]);
}

pub fn kill_all(processes: &[u32]) {
    #[cfg(windows)]
    let ended = Command::new("taskkill").arg("/f").args(processes.iter().flat_map(|process| ["/pid".to_string(), process.to_string()])).output();
    #[cfg(unix)]
    let ended = Command::new("kill").arg("-9").args(processes.iter().map(u32::to_string)).output();
    assert!(ended.unwrap().status.success(), "one of the processes {processes:?} was not there");
}

pub fn ask(lease: &Lease, event: &str, body: &str) -> io::Result<(u16, Value)> {
    let nonce = proof::random()?;
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let (status, text) = http::send(lease.port, "POST", &format!("/event/{event}"), &headers, body, WAIT)?;
    let answer = proof::open(&lease.token, &nonce, &text);
    assert_eq!(answer.is_none(), status == REFUSED, "every answer but a refusal is proved");
    Ok((status, answer.unwrap_or_default()))
}

#[cfg(windows)]
pub fn link(target: &str, link: &str) {
    let quoted = |path: &str| path.replace('/', "\\");
    let done = Command::new("cmd").args(["/c", "mklink", "/J", &quoted(link), &quoted(target)]).stdout(Stdio::null()).status().unwrap();
    assert!(done.success());
}

#[cfg(unix)]
pub fn link(target: &str, link: &str) {
    std::os::unix::fs::symlink(target, link).unwrap();
}
