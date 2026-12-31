//! A clean is judged by the folder cargo deletes, whatever names it: an alias, a setting, a variable or a manifest. Each case
//! runs the real cargo, so a rule that cargo does not follow shows as a folder deleted under its user or a clean refused in vain.
#![cfg(windows)]

mod support;

use std::path::Path;

use kit_broker::lock::hostname;
use kit_broker::slots::iso_time::iso_string;
use serde_json::json;
use support::Fixture;

const FOLDERS: [&str; 4] = ["game/target", "one", "two", "in alias"];
const REFUSED: i32 = 64;
const ALIASES: &str = "[alias]\nwipe = \"clean\"\nwipe-far = \"wipe --target-dir ../one\"\nwipe-in = [\"--config\", \"build.target-dir='../in alias'\", \"clean\"]\nlook = \"tree\"\nself = \"self\"\n";

struct Machine(Fixture);

impl Machine {
    fn new(name: &str) -> Machine {
        let mut at = Fixture::new(name, 4);
        at.game();
        at.write("game/.cargo/config.toml", ALIASES);
        std::fs::create_dir_all(at.path("holders")).unwrap();
        at.env.set("CLAUDE_KIT_HOLDERS_DIR", &at.path("holders"));
        at.env.set("CLAUDE_KIT_BUILD_WRITER", "session-me|");
        assert!(std::process::Command::new("git").args(["init", "-q", &at.path("game")]).status().unwrap().success());
        Machine(at)
    }

    /// A build of another session, started elsewhere, that writes to `folder`.
    fn used(&self, folder: &str) {
        let hold = json!({
            "pid": std::process::id(), "host": hostname(), "jobs": 1, "label": "cargo test -p x", "cwd": self.0.path("."),
            "ts": iso_string(kit_base::Clock::system().now_ms), "writer": "session-other|", "targetDir": self.0.path(folder),
        });
        self.0.write("slots/slot-other", &hold.to_string());
    }

    /// Runs one cargo line with a built file in each folder: the exit code, the folders deleted and what was said.
    fn run(&self, args: &[&str], vars: &[(&str, &str)]) -> (i32, Vec<&'static str>, String) {
        for folder in FOLDERS {
            self.0.write(&format!("{folder}/debug/built.txt"), "built");
        }
        let ran = self.0.rust(&self.0.path("game"), args).envs(vars.iter().copied()).output().unwrap();
        let gone = FOLDERS.into_iter().filter(|folder| !Path::new(&self.0.path(&format!("{folder}/debug/built.txt"))).exists()).collect();
        (ran.status.code().unwrap(), gone, String::from_utf8_lossy(&ran.stderr).into_owned())
    }

    /// The line deletes `folders` while another folder is in use, and is refused while any of them is.
    fn cleans(&self, args: &[&str], vars: &[(&str, &str)], folders: &[&str]) {
        for used in FOLDERS {
            self.used(used);
            let (code, gone, said) = self.run(args, vars);
            if folders.contains(&used) {
                assert!(code == REFUSED && gone.is_empty() && said.contains("session-other, running pid"), "{args:?} {vars:?}, {used} in use: {code} {gone:?} {said}");
            } else {
                assert!(code == 0 && gone == folders, "{args:?} {vars:?}, {used} in use: {code} {gone:?} {said}");
            }
        }
    }

    fn refuses(&self, args: &[&str], why: &str) {
        let (code, gone, said) = self.run(args, &[]);
        assert!(code == REFUSED && gone.is_empty() && said.contains(why) && said.contains("NOT CLEANED"), "{args:?}: {code} {gone:?} {said}");
    }
}

#[test]
fn a_clean_through_an_alias_is_judged_by_the_folder_it_deletes() {
    let m = Machine::new("line-alias");
    m.cleans(&["wipe"], &[], &["game/target"]);
    m.cleans(&["wipe-far"], &[], &["one"]);
    m.cleans(&["wipe-in"], &[], &["in alias"]);
    m.cleans(&["--config", "build.target-dir='../one'", "wipe-in"], &[], &["in alias"]);
    m.cleans(&["zap", "--target-dir", "../two"], &[("CARGO_ALIAS_ZAP", "clean")], &["two"]);
}

#[test]
fn a_clean_with_a_setting_is_judged_by_the_folder_it_deletes() {
    let m = Machine::new("line-config");
    m.cleans(&["--config", "build.target-dir='../one'", "clean"], &[], &["one"]);
    m.cleans(&["clean", "--config=build.target-dir='../one'"], &[], &["one"]);
    // A path in a config file is taken from the folder above the file's own.
    m.0.write("own/set.toml", "[build]\ntarget-dir = 'two'\n");
    m.cleans(&["wipe", "--config", "../own/set.toml"], &[], &["two"]);
}

#[test]
fn a_clean_of_a_build_folder_apart_is_judged_by_both() {
    let m = Machine::new("line-build-dir");
    m.cleans(&["clean", "--config", "build.build-dir='../one'"], &[], &["game/target", "one"]);
    m.cleans(&["clean", "--target-dir", "../two"], &[("CARGO_BUILD_BUILD_DIR", "../one")], &["one", "two"]);
}

#[test]
fn the_variable_goes_before_a_setting_and_after_the_option() {
    let m = Machine::new("line-variable");
    let variable = [("CARGO_TARGET_DIR", "../one")];
    m.cleans(&["clean"], &variable, &["one"]);
    m.cleans(&["wipe-in"], &variable, &["one"]);
    m.cleans(&["clean", "--target-dir=../two"], &variable, &["two"]);
}

#[test]
fn what_cargo_does_not_tell_is_refused() {
    let m = Machine::new("line-unread");
    m.used("two");
    m.refuses(&["self"], "the alias `self` stands for itself");
    m.0.write("game/Cargo.toml", "[package\n");
    for args in [&["clean"][..], &["wipe"], &["clean", "--target-dir", "../one"]] {
        m.refuses(args, "Cannot tell whether another session is using this folder");
    }
    m.refuses(&["clean", "--manifest-path", "../none/Cargo.toml"], "none");
    m.0.write("game/.cargo/config.toml", "[alias\n");
    m.refuses(&["wipe"], "Cannot tell whether this command is a clean");
}

#[test]
fn an_alias_of_something_else_runs() {
    let m = Machine::new("line-other");
    m.used("game/target");
    for (args, vars) in [(["look"], &[][..]), (["wipe"], &[("CARGO_ALIAS_WIPE", "tree")])] {
        let (code, gone, said) = m.run(&args, vars);
        assert!(code == 0 && gone.is_empty(), "{args:?}: {code} {said}");
    }
}
