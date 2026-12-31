//! A clean is judged by the folder cargo deletes, whatever names it, or refused. Each case runs the real cargo, so a rule that
//! cargo does not follow shows as a folder deleted under its user or a clean refused in vain.
#![cfg(windows)]

mod support;

use std::path::Path;

use kit_broker::lock::hostname;
use kit_broker::slots::iso_time::iso_string;
use serde_json::json;
use support::Fixture;

const FOLDERS: [&str; 5] = ["game/target", "one", "two", "in alias", "other/target"];
/// What cleans of a profile, a package and the documentation delete.
const FILES: [&str; 5] = ["debug/built.txt", "debug/.fingerprint/game-0123456789abcdef/x", "release/built.txt", "release/.fingerprint/game-0123456789abcdef/x", "doc/x"];
const REFUSED: i32 = 64;
const ALIASES: &str = "[alias]\nwipe = \"clean\"\nwipe-one = \"clean --target-dir ../one\"\nwipe-far = \"wipe --target-dir ../one\"\nwipe-in = [\"--config\", \"build.target-dir='../in alias'\", \"clean\"]\nwipe-c = [\"-C\", \"../other\", \"clean\"]\nwipe-z = \"-Zunstable-options clean\"\nbare = \"-q\"\nlook = \"tree\"\nself = \"self\"\n\n[alias.a]\nb = \"clean\"\n";

struct Machine(Fixture);

impl Machine {
    fn new(name: &str) -> Machine {
        let mut at = Fixture::new(name, 4);
        at.game();
        at.write("game/.cargo/config.toml", ALIASES);
        at.write("other/Cargo.toml", "[package]\nname = \"other\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n");
        at.write("other/src/lib.rs", "");
        std::fs::create_dir_all(at.path("holders")).unwrap();
        at.env.set("CLAUDE_KIT_HOLDERS_DIR", &at.path("holders"));
        at.env.set("CLAUDE_KIT_BUILD_WRITER", "session-me|");
        // The options of a nightly cargo work too.
        at.env.set("RUSTC_BOOTSTRAP", "1");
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

    /// Runs one cargo line with built files in each folder: the exit code, the folders it deleted from and what was said.
    fn run(&self, args: &[&str], vars: &[(&str, &str)]) -> (i32, Vec<&'static str>, String) {
        let files = |folder: &str| FILES.map(|file| format!("{folder}/{file}"));
        for file in FOLDERS.iter().flat_map(|folder| files(folder)) {
            self.0.write(&file, "built");
        }
        let ran = self.0.rust(&self.0.path("game"), args).envs(vars.iter().copied()).output().unwrap();
        let gone = FOLDERS.into_iter().filter(|folder| files(folder).iter().any(|file| !Path::new(&self.0.path(file)).exists())).collect();
        (ran.status.code().unwrap(), gone, String::from_utf8_lossy(&ran.stderr).into_owned())
    }

    /// The line deletes from `folders` while another folder is in use, and is refused while any of them is.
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
    m.cleans(&["wipe-one"], &[], &["one"]);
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
    m.cleans(&["clean", "--manifest-path", "../other/Cargo.toml"], &[], &["other/target"]);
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
    m.cleans(&["clean", "--config", "build.target-dir='../two'"], &variable, &["one"]);
    m.cleans(&["clean", "--target-dir=../two"], &variable, &["two"]);
}

#[test]
fn a_clean_in_another_form_is_refused_with_the_plain_one() {
    let m = Machine::new("line-forms");
    let forms = [
        &["a.b"][..], &["-vZunstable-options", "clean"], &["-Zunstable-options", "-qC", "../other", "clean"], &["-Zunstable-options", "-C", "../other", "wipe"],
        &["wipe-c"], &["wipe-z"], &["wipe-in"], &["wipe-far"], &["bare", "clean"], &["clean", "-pgame"],
    ];
    for args in forms {
        m.refuses(args, "Write a clean so: cargo [+toolchain] clean");
    }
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

/// Numbers that come again with the same seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % count
    }

    /// Up to `most` of `forms`, each as its words.
    fn some(&mut self, forms: &[&[&'static str]], most: usize) -> Vec<&'static str> {
        (0..self.below(most + 1)).flat_map(|_| forms[self.below(forms.len())].to_vec()).collect()
    }
}

const AHEAD: &[&[&str]] = &[
    &["-q"], &["-vv"], &["-qv"], &["--offline"], &["--color", "never"], &["--color=never"], &["--config", "build.target-dir='../one'"], &["--config=build.build-dir='../two'"],
    &["--config", "alias.look='clean'"], &["-Zunstable-options"], &["-Z", "unstable-options"], &["-vZunstable-options"], &["-qZ", "unstable-options"], &["-C", "../other"],
    &["-C../other"], &["-qC", "../other"], &["-qC../other"], &["--"], &["--list"],
];
const COMMANDS: &[&str] = &["clean", "clean", "clean", "wipe", "wipe-one", "wipe-far", "wipe-in", "wipe-c", "wipe-z", "bare", "look", "a.b", "zap", "build-not"];
const BEHIND: &[&[&str]] = &[
    &["-q"], &["-r"], &["--release"], &["-qr"], &["-p", "game"], &["-pgame"], &["-p=game"], &["--package=game"], &["--package"], &["--profile", "dev"], &["--doc"], &["--workspace"],
    &["--target-dir", "../one"], &["--target-dir=../two"], &["--manifest-path", "../other/Cargo.toml"], &["--config", "build.target-dir='../two'"],
    &["--config=build.build-dir='../one'"], &["--dry-run"], &["-n"], &["-qn"], &["-C", "../other"], &["-Zunstable-options"], &["--"], &["clean"], &["help"], &["--help"], &["--locked"],
];
const VARIABLES: &[&[(&str, &str)]] = &[&[], &[], &[("CARGO_TARGET_DIR", "../two")], &[("CARGO_BUILD_TARGET_DIR", "../one")], &[("CARGO_ALIAS_ZAP", "clean")], &[("CARGO_ALIAS_BARE", "clean -r")]];
const LINES: usize = 120;
const ENOUGH: usize = 40;

/// Checks that each made-up line is refused, deletes nothing, or is refused while a folder it deletes from is in use; the
/// number that deleted.
fn made_up_lines(seed: u64) -> usize {
    let m = Machine::new(&format!("line-dice-{seed}"));
    let (mut dice, mut deleted) = (Dice(seed), 0);
    for _ in 0..LINES {
        let line = [dice.some(AHEAD, 2), vec![COMMANDS[dice.below(COMMANDS.len())]], dice.some(BEHIND, 3)].concat();
        let vars = VARIABLES[dice.below(VARIABLES.len())];
        let _ = std::fs::remove_file(m.0.path("slots/slot-other"));
        let (code, gone, said) = m.run(&line, vars);
        assert!(gone.is_empty() || code != REFUSED, "{line:?} {vars:?}, seed {seed}: refused, and {gone:?} went: {said}");
        deleted += usize::from(!gone.is_empty());
        for used in gone {
            m.used(used);
            let (code, gone, said) = m.run(&line, vars);
            assert!(code == REFUSED && gone.is_empty(), "{line:?} {vars:?}, seed {seed}: {used} in use, and {gone:?} went: {said}");
        }
    }
    deleted
}

#[test]
fn a_line_made_up_from_cargos_options_never_deletes_a_folder_in_use() {
    let seeds: Vec<_> = (1..=6).map(|seed| std::thread::spawn(move || made_up_lines(seed))).collect();
    let deleted: usize = seeds.into_iter().map(|seed| seed.join().unwrap()).sum();
    assert!(deleted >= ENOUGH,"{deleted} lines deleted, too few to tell");
}
