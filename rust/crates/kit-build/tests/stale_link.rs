//! A link that fails on a symbol only stale units can ask for clears what was kept of the crate that asks, in the folder it was
//! linked in and nowhere else, so the same command sent again compiles it anew (KIT-T2717).
#![cfg(windows)]

mod support;

use std::process::{Command, Output};

use support::{Fixture, GAME_LIB};

/// A symbol as the compiler names its own constants, which no object defines.
const ASKS: &str = "extern \"C\" {\n    #[link_name = \"anon.0a1b.7.llvm.99\"]\n    fn kept() -> u32;\n}\n\npub fn one() -> u32 {\n    unsafe { kept() }\n}\n";
const AGAIN: &str = "Send the same command again.";

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

struct Game {
    at: Fixture,
    dir: String,
}

impl Game {
    fn new(name: &str) -> Game {
        let at = Fixture::new(name, 4);
        let dir = at.game();
        at.write("game/src/lib.rs", ASKS);
        Game { at, dir }
    }

    fn cargo(&self, args: &[&str]) -> Output {
        self.at.rust(&self.dir, args).output().unwrap()
    }

    fn test(&self) -> Output {
        self.cargo(&["test", "--test", "aim"])
    }

    /// The units and the library files of the crate `game` in a folder of `target`.
    fn kept(&self, profile: &str) -> (usize, usize) {
        let count = |folder: &str, start: &str, end: &str| self.at.names_in(&format!("game/target/{profile}/{folder}")).iter().filter(|name| name.starts_with(start) && name.ends_with(end)).count();
        (count("incremental", "game-", ""), count("deps", "libgame-", ".rlib"))
    }
}

/// `target/debug` is a link to another drive in every project of this machine, beside a release and a saved copy that are not.
#[test]
fn a_linked_profile_folder_is_cleared_and_its_plain_neighbours_stay() {
    let game = Game::new("stale-linked");
    let far = game.at.path("far");
    std::fs::create_dir_all(&far).unwrap();
    std::fs::create_dir_all(game.at.path("game/target")).unwrap();
    let made = Command::new("cmd").args(["/C", "mklink", "/J", &game.at.path("game/target/debug"), &far]).output().unwrap();
    assert!(made.status.success(), "{}", said(&made));
    // The library of a source that asks for the symbol takes the place of the one built since, which cargo takes for fresh.
    let build = || assert!(game.cargo(&["build", "--lib"]).status.success());
    build();
    let library = game.at.names_in("far/deps").into_iter().find(|name| name.starts_with("libgame-") && name.ends_with(".rlib")).expect("a library");
    let (built, stale) = (game.at.path(&format!("far/deps/{library}")), game.at.path("stale.rlib"));
    std::fs::copy(&built, &stale).unwrap();
    game.at.write("game/src/lib.rs", GAME_LIB);
    build();
    std::fs::copy(&stale, &built).unwrap();
    for neighbour in ["release", "debug-old-on-D"] {
        game.at.write(&format!("game/target/{neighbour}/deps/{library}"), "a library");
        game.at.write(&format!("game/target/{neighbour}/incremental/game-1abc/dep-graph.bin"), "a unit");
    }

    let failed = game.test();
    assert_eq!(failed.status.code(), Some(101), "{}", said(&failed));
    assert!(said(&failed).contains("1 library of game in") && said(&failed).contains(AGAIN), "{}", said(&failed));
    assert_eq!(game.kept("debug"), (0, 0));
    for neighbour in ["release", "debug-old-on-D"] {
        assert_eq!(game.kept(neighbour), (1, 1), "{neighbour}");
    }
    let again = game.test();
    assert!(again.status.success() && said(&again).contains("Compiling game v0.1.0"), "{}", said(&again));
}

/// Where the sources themselves ask for the symbol, the clearing does not help, and nobody is sent round again.
#[test]
fn a_crate_is_cleared_once_until_a_source_changes() {
    let game = Game::new("stale-once");
    let first = game.test();
    assert!(said(&first).contains(AGAIN), "{}", said(&first));
    let second = game.test();
    assert!(said(&second).contains("Compiling game v0.1.0"), "the library is not taken for fresh: {}", said(&second));
    assert!(said(&second).contains("game was cleared for this before") && !said(&second).contains(AGAIN), "{}", said(&second));
    assert!(game.kept("debug").0 > 0, "what the second run built stays");
    game.at.write("game/src/lib.rs", &format!("{ASKS}\npub fn two() {{}}\n"));
    assert!(said(&game.test()).contains(AGAIN), "a source changed");
    // A symbol the sources ask for by a name of their own is their fault alone.
    game.at.write("game/src/lib.rs", &ASKS.replace("anon.0a1b.7.llvm.99", "never_defined"));
    let failed = game.test();
    assert!(said(&failed).contains("never_defined") && !said(&failed).contains("was cleared"), "{}", said(&failed));
    assert!(game.kept("debug").0 > 0);
}
