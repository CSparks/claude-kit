//! The launchers in `bin/` start this program when the published copy holds it, with the words and the exit code intact.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const BIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../bin");

/// A launcher, words it refuses, and how: the refusal names a word as it was typed, so it shows what the program got.
struct Launched {
    name: &'static str,
    words: &'static [&'static str],
    refusal: &'static str,
    code: i32,
}

const LAUNCHED: &[Launched] = &[
    Launched { name: "code-graph", words: &["two words"], refusal: "code-graph: 'two words' is not a directory", code: 2 },
    Launched { name: "asked", words: &["answer", "two words", "an answer"], refusal: "asked: no question \"two words\"; asked list shows them", code: 1 },
    Launched { name: "claims", words: &["--done", "two words"], refusal: "claims --done: refused, the kit could not tell who calls.", code: 2 },
    Launched { name: "gate-strictness", words: &["mark", "a-check", "two words"], refusal: "usage: gate-strictness mark", code: 1 },
    Launched { name: "t", words: &["note", "x", "--two words"], refusal: "t: unknown flag --two words", code: 2 },
    Launched {
        name: "cap",
        words: &["--project", "two words", "x"],
        refusal: "cap: refused, nothing was written: --project \"two words\" matches no registered project. Known: (registry empty)",
        code: 1,
    },
    Launched { name: "builds", words: &["--wait", "x", "--writer", "two words"], refusal: "builds --wait: \"two words\" is not a known writer", code: 2 },
    Launched { name: "move-lines", words: &["a.rs", "two words"], refusal: "move-lines: bad spec 'two words': use <ranges>=<dest>", code: 1 },
    Launched { name: "restore-tree", words: &["--two words", "a"], refusal: "restore-tree: unknown option --two words; usage: restore-tree", code: 1 },
    Launched { name: "duplicates", words: &["two words", "a"], refusal: "usage: duplicates <folder>", code: 2 },
    Launched { name: "rem", words: &["--project", "two words", "list"], refusal: "rem: --project \"two words\" matches no registered project.", code: 1 },
];

/// A published copy that holds the program and a store of its own to refuse words in.
struct Published(PathBuf);

impl Published {
    fn new(name: &str) -> Published {
        let home = std::env::temp_dir().join(format!("kit launch {name} {}", std::process::id()));
        let bin = home.join("current/bin");
        std::fs::create_dir_all(&bin).expect("folder");
        for held in ["kit-cap", "kit-builds", "kit-records", "kit-graph", "kit-files"] {
            std::fs::create_dir_all(home.join("current/rust/crates").join(held)).expect("folder");
        }
        std::fs::copy(PROGRAM, bin.join(Path::new(PROGRAM).file_name().expect("a name"))).expect("copied");
        std::fs::write(home.join("registry.json"), "{}").expect("registry");
        Published(home)
    }

    fn check(&self, mut command: Command, launched: &Launched) {
        command.args(launched.words).current_dir(&self.0).env("CLAUDE_KIT_RUNTIME", &self.0).env("CLAUDE_KIT_REGISTRY", self.0.join("registry.json"));
        // An agent's shell, where a wait checks the writer it is given.
        command.env_remove("CLAUDE_KIT_LIVE").env_remove("CLAUDE_CODE_SESSION_ID").env("CLAUDECODE", "1");
        command.env("CLAUDE_HOME", self.0.join("home")).env("CLAUDE_KIT_TURN_STATE", self.0.join("turns"));
        let Output { stdout, stderr, status } = command.output().expect("started");
        let said = String::from_utf8_lossy(&stderr) + String::from_utf8_lossy(&stdout);
        assert!(said.starts_with(launched.refusal) && status.code() == Some(launched.code), "{}: {status} {said}", launched.name);
    }
}

impl Drop for Published {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_shell_launchers_start_the_program() {
    let published = Published::new("sh");
    for launched in LAUNCHED {
        let mut command = Command::new("sh");
        command.arg(format!("{BIN}/{}", launched.name));
        published.check(command, launched);
    }
}

/// The launchers with no script behind them, copied beside a checkout's own build, start that build with `CLAUDE_KIT_LIVE=1`
/// alone, and without a program say so.
#[test]
fn a_launcher_without_a_script_starts_the_checkouts_build_or_says_what_is_missing() {
    let home = std::env::temp_dir().join(format!("kit launch live {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let (bin, built) = (home.join("kit dir/bin"), home.join("kit dir/rust/target/debug"));
    std::fs::create_dir_all(&bin).and_then(|()| std::fs::create_dir_all(&built)).expect("folders");
    std::fs::copy(PROGRAM, built.join(Path::new(PROGRAM).file_name().expect("a name"))).expect("copied");
    let mut checked = 0;
    for launched in LAUNCHED {
        let held = std::fs::read_to_string(Path::new(BIN).join(launched.name)).expect("a launcher");
        if held.contains("\nscript=") {
            continue;
        }
        checked += 1;
        for end in if cfg!(windows) { &["", ".cmd"][..] } else { &[""] } {
            let copy = bin.join(format!("{}{end}", launched.name));
            std::fs::copy(Path::new(BIN).join(format!("{}{end}", launched.name)), &copy).expect("copied");
            for (live, words, code) in [("1", launched.refusal.to_string(), launched.code), ("", format!("{}: no kit program ", launched.name), 1)] {
                let mut command = if end.is_empty() { Command::new("sh") } else { Command::new(&copy) };
                if end.is_empty() {
                    command.arg(&copy);
                }
                command.args(launched.words).current_dir(&home).env("CLAUDE_KIT_RUNTIME", home.join("none")).env("CLAUDE_KIT_LIVE", live);
                command.env("CLAUDE_KIT_REGISTRY", home.join("registry.json"));
                let Output { stderr, status, .. } = command.output().expect("started");
                let said = String::from_utf8_lossy(&stderr);
                assert!(said.starts_with(&words) && status.code() == Some(code), "{}{end}, live {live:?}: {status} {said}", launched.name);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&home);
    assert!(checked > 0, "no launcher without a script");
}

#[cfg(windows)]
#[test]
fn the_cmd_launchers_start_the_program() {
    let published = Published::new("cmd");
    for launched in LAUNCHED {
        published.check(Command::new(Path::new(BIN).join(format!("{}.cmd", launched.name))), launched);
    }
}
