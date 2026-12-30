//! The launchers in `bin/` start this program when the published copy holds it, with the words and the exit code intact.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kit");
const BIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../bin");
const LAUNCHED: [&str; 1] = ["t"];

/// A published copy that holds the program and a store of its own to refuse words in.
struct Published(PathBuf);

impl Published {
    fn new(name: &str) -> Published {
        let home = std::env::temp_dir().join(format!("kit launch {name} {}", std::process::id()));
        let bin = home.join("current/bin");
        std::fs::create_dir_all(&bin).expect("folder");
        std::fs::copy(PROGRAM, bin.join(Path::new(PROGRAM).file_name().expect("a name"))).expect("copied");
        std::fs::write(home.join("registry.json"), "{}").expect("registry");
        Published(home)
    }

    fn run(&self, mut command: Command) -> Output {
        command.current_dir(&self.0).env("CLAUDE_KIT_RUNTIME", &self.0).env("CLAUDE_KIT_REGISTRY", self.0.join("registry.json"));
        command.env_remove("CLAUDE_KIT_LIVE").env_remove("CLAUDE_CODE_SESSION_ID");
        command.output().expect("started")
    }
}

impl Drop for Published {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The refusal of an option names it as it was typed, so it shows the words the program got.
fn check(done: &Output, launcher: &str) {
    let told = String::from_utf8_lossy(&done.stderr);
    assert_eq!((told.trim_end(), done.status.code()), ("t: unknown flag --two words", Some(2)), "{launcher}");
}

#[test]
fn the_shell_launchers_start_the_program() {
    let published = Published::new("sh");
    for name in LAUNCHED {
        let mut command = Command::new("sh");
        command.arg(format!("{BIN}/{name}")).args(["note", "--two words"]);
        check(&published.run(command), name);
    }
}

#[cfg(windows)]
#[test]
fn the_cmd_launchers_start_the_program() {
    let published = Published::new("cmd");
    for name in LAUNCHED {
        let mut command = Command::new(Path::new(BIN).join(format!("{name}.cmd")));
        command.args(["note", "--two words"]);
        check(&published.run(command), name);
    }
}
