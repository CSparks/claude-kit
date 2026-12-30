//! The launchers in `bin/` start this program when the published copy holds it, with the words and the exit code intact.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const BIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../bin");
/// A launcher, words it refuses, and how: the refusal names a word as it was typed, so it shows what the program got.
const LAUNCHED: [(&str, [&str; 3], &str, i32); 2] = [
    ("t", ["note", "x", "--two words"], "t: unknown flag --two words", 2),
    ("cap", ["--project", "two words", "x"], "cap: refused, nothing was written: --project \"two words\" matches no registered project. Known: (registry empty)", 1),
];

/// A published copy that holds the program and a store of its own to refuse words in.
struct Published(PathBuf);

impl Published {
    fn new(name: &str) -> Published {
        let home = std::env::temp_dir().join(format!("kit launch {name} {}", std::process::id()));
        let bin = home.join("current/bin");
        std::fs::create_dir_all(&bin).expect("folder");
        std::fs::create_dir_all(home.join("current/rust/crates/kit-cap")).expect("folder");
        std::fs::copy(PROGRAM, bin.join(Path::new(PROGRAM).file_name().expect("a name"))).expect("copied");
        std::fs::write(home.join("registry.json"), "{}").expect("registry");
        Published(home)
    }

    fn check(&self, mut command: Command, words: [&str; 3], refusal: &str, code: i32) {
        command.args(words).current_dir(&self.0).env("CLAUDE_KIT_RUNTIME", &self.0).env("CLAUDE_KIT_REGISTRY", self.0.join("registry.json"));
        command.env_remove("CLAUDE_KIT_LIVE").env_remove("CLAUDE_CODE_SESSION_ID");
        let Output { stderr, status, .. } = command.output().expect("started");
        assert_eq!((String::from_utf8_lossy(&stderr).trim_end(), status.code()), (refusal, Some(code)));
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
    for (name, words, refusal, code) in LAUNCHED {
        let mut command = Command::new("sh");
        command.arg(format!("{BIN}/{name}"));
        published.check(command, words, refusal, code);
    }
}

#[cfg(windows)]
#[test]
fn the_cmd_launchers_start_the_program() {
    let published = Published::new("cmd");
    for (name, words, refusal, code) in LAUNCHED {
        published.check(Command::new(Path::new(BIN).join(format!("{name}.cmd"))), words, refusal, code);
    }
}
