//! A machine of throwaway stores on which this program and the JavaScript answer the same line, each with a database of its
//! own. `Machine::empty` with no registry written reads the real stores of this machine, and changes none of them.
//! Each test file uses a part of this.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/q.mjs");
const REGISTRY: &str = "CLAUDE_KIT_REGISTRY";
/// Lines of a difference that are printed.
const LINES_SHOWN: usize = 3;

pub struct Machine(pub PathBuf);

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn item(head: &str, body: &str) -> String {
    format!("---\n{head}\n---\n\n{body}\n")
}

impl Machine {
    pub fn empty(name: &str) -> Machine {
        let home = std::env::temp_dir().join(format!("kit-q-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Machine(home)
    }

    /// The project `road` with an item of each kind, its repo indexed, and a second project.
    pub fn with_projects(name: &str) -> Machine {
        let machine = Machine::empty(name);
        let road = machine.0.join("road");
        write(&road.join(".ai/config.yml"), "ids:\n  key: RD\n  pad: 3\n");
        write(&road.join(".ai/tickets/RD-T001-width.md"), &item("id: RD-T001\ntitle: Road-width of a bend\ntype: bug\nstatus: todo\npriority: high", "The bend is too narrow for a lorry."));
        write(&road.join(".ai/decisions/RD-D001-bend.md"), &item("id: RD-D001\ntitle: Bends\nstatus: decided", "**Rejected:** a narrow bend.\n\n**Decision:** Every bend\n  widens.\n\nMore."));
        write(&road.join(".ai/notes/RD-N001.md"), &item("id: RD-N001\ntitle: Kerbs", "Kerbs are grey."));
        write(&road.join("docs/bend.md"), "# Notes\nA lorry needs a wide bend, twelve metres.\n");
        write(&road.join("src/bend.rs"), "pub fn bend_width() {}\npub struct LorryTurn;\nfn other() {}\n");
        let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(&road).status().unwrap().success());
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"]);
        write(&machine.0.join("sea/.ai/config.yml"), "ids:\n  key: SEA\n");
        write(&machine.0.join("sea/.ai/tickets/SEA-T001.md"), &item("id: SEA-T001\ntitle: Harbour bend\ntype: feature\nstatus: done", "A narrow channel."));
        let projects = serde_json::json!({ "projects": { "road": road, "sea": machine.0.join("sea") } });
        write(&machine.0.join("registry.json"), &projects.to_string());
        machine
    }

    fn run(&self, side: &str, mut command: Command, words: &[String], cwd: &Path) -> Output {
        command.args(words).current_dir(cwd).env("CLAUDE_KIT_DB", self.0.join(side).join("items.db")).env("CLAUDE_KIT_BUG_STORE", &self.0);
        for name in ["CLAUDE_CODE_SESSION_ID", "CLAUDE_KIT_UNBOUNDED_AI"] {
            command.env_remove(name);
        }
        let registry = self.0.join("registry.json");
        if registry.exists() {
            command.env(REGISTRY, registry).env("CLAUDE_KIT_CODE_INDEX_DIR", self.0.join(side).join("index"));
        }
        command.output().unwrap()
    }

    pub fn node(&self, words: &[String], cwd: &Path) -> Output {
        let mut node = Command::new("node");
        node.arg(SCRIPT);
        self.run("node", node, words, cwd)
    }

    pub fn rust(&self, words: &[String], cwd: &Path) -> Output {
        self.run("rust", Command::new(env!("CARGO_BIN_EXE_kit-q")), words, cwd)
    }

    /// This program where it finds no other to start, so a line it gives to Node fails.
    pub fn rust_alone(&self, words: &[String], cwd: &Path) -> Output {
        let mut program = Command::new(env!("CARGO_BIN_EXE_kit-q"));
        program.env("PATH", "");
        self.run("rust", program, words, cwd)
    }
}

/// What differs between two answers to one line, from the first line that does; `None` when nothing does.
pub fn difference(words: &[String], old: &Output, new: &Output) -> Option<String> {
    let told = |out: &Output| format!("exit {:?}\n{}\u{0}\n{}", out.status.code(), String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    let (old, new) = (told(old), told(new));
    let at = old.split('\n').zip(new.split('\n')).take_while(|(a, b)| a == b).count();
    let from = |text: &str| text.split('\n').skip(at).take(LINES_SHOWN).map(str::to_string).collect::<Vec<_>>();
    (old != new).then(|| format!("{words:?} from line {at}\n  node {:?}\n  rust {:?}", from(&old), from(&new)))
}
