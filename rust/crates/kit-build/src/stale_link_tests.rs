use super::*;

const LLD: &str = r#"error: linking with `rust-lld.exe` failed: exit code: 1
  = note: "rust-lld.exe" "D:\\g\\target\\debug\\deps\\rustc4uRW21\\symbols.o" "E:\\b\\debug\\deps/librg_worldgen-87ad9e6a956a3017.rlib" "/OUT:D:\\g\\target\\debug\\deps\\segments_floors-f01a2d94f048e218.exe"
  = note: rust-lld: error: undefined symbol: anon.abb7.38.llvm.1001
          >>> referenced by D:\g\src\rg_noise-0123456789abcdef.rlib\mod.rs:825
          >>>               librg_worldgen-87ad9e6a956a3017.rlib(rg_worldgen-87ad9e6a956a3017.a0p4.1o59.rcgu.o):(x)
          >>> referenced 174 more times

          rust-lld: error: undefined symbol: sqlite3_open
          >>> referenced by db.rs:1
          >>>               libsqlite-0123456789abcdef.rlib(sqlite-0123456789abcdef.a.rcgu.o):(x)
          rust-lld: warning: libzip-0123456789abcdef.rlib(zip.o): locally defined symbol
error: could not compile `rg-worldgen` (test "segments_floors") due to 1 previous error
error[E0308]: mismatched types
error: could not compile `other` (lib) due to 1 previous error
"#;

fn read(log: &str) -> Option<(Option<String>, Vec<(String, bool)>)> {
    Stale::of(log).map(|stale| (stale.folder, stale.crates.into_iter().map(|one| (one.name, !one.libraries.is_empty())).collect()))
}

/// Only the crate that asks for the symbol is named: no library of a warning or of another fault, and no crate that failed to
/// compile beside it.
#[test]
fn the_linkers_lines_name_the_folder_and_the_crate() {
    let named = Some((Some(r"D:\g\target\debug".to_string()), vec![("rg_worldgen".to_string(), true)]));
    assert_eq!(read(LLD), named);
    let kept: Vec<String> = LLD.lines().filter(|line| is_link_failure(line)).map(str::to_string).chain(LLD.lines().filter_map(said_by_linker)).collect();
    assert_eq!(read(&kept.join("\n")), named, "{kept:?}");
    assert_eq!(read(&LLD.replace("/OUT:", "/PDB:")), named, "the symbols beside the output name the folder too");
    assert_eq!(read(&LLD.replace("anon.abb7.38.llvm.1001", "sqlite3_close")), None, "a symbol the sources ask for");
    assert_eq!(read("error[E0308]: mismatched types\nerror: could not compile `a`"), None);
}

#[test]
fn microsofts_lines_and_a_programs_own_objects_are_read() {
    let microsofts = r#"error: linking with `link.exe` failed: exit code: 1120
  = note: "link.exe" "/OUT:C:\\g\\target\\x86_64-pc-windows-msvc\\release\\examples\\show.exe"
  = note: libone-0123456789abcdef.rlib(one.rcgu.o) : error LNK2019: unresolved external symbol anon.0a.7.llvm.9 referenced in function x
          show-0123456789abcdef.show.1a2b.rcgu.o : error LNK2001: unresolved external symbol anon.0b.8.llvm.9
"#;
    let named = Some((Some(r"C:\g\target\x86_64-pc-windows-msvc\release".to_string()), vec![("one".to_string(), true), ("show".to_string(), false)]));
    assert_eq!(read(microsofts), named);
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("kit-build-stale-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        Folder(PathBuf::from(jspath::realpath(root.to_str().unwrap()).unwrap()))
    }

    fn made(&self, rel: &str) -> PathBuf {
        let dir = self.0.join(rel);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_a_profile_folder_of_the_builds_own_target_is_taken() {
    let folder = Folder::new("profiles");
    let (debug, platform, away) = (folder.made("target/debug"), folder.made("target/x/debug"), folder.made("elsewhere/debug"));
    let target = folder.0.join("target");
    let taken = |named: &Path| profile_of(target.to_str().unwrap(), named.to_str().unwrap());
    assert_eq!(taken(&debug), Ok(debug.clone()));
    assert_eq!(taken(&platform), Ok(platform.clone()));
    for refused in [&away, &target, &folder.made("target/a/b/debug"), &target.join("gone"), &target.join("..")] {
        assert!(taken(refused).is_err(), "{}", refused.display());
    }
}

#[test]
fn a_folder_another_cargo_has_locked_is_left() {
    let folder = Folder::new("locks");
    let profile = folder.made("target/debug");
    let lock = File::create(profile.join(".cargo-lock")).unwrap();
    assert_eq!(locks_of(&profile).map(|held| held.len()), Ok(1));
    lock.lock().unwrap();
    assert!(locks_of(&profile).unwrap_err().contains("another cargo uses"));
}

/// A library without units was not made from any, such as one of a registry.
#[test]
fn a_library_without_units_stays() {
    let folder = Folder::new("third");
    let (deps, _) = (folder.made("debug/deps"), folder.made("debug/incremental/game-1a"));
    let library = "libzip-0123456789abcdef.rlib".to_string();
    std::fs::write(deps.join(&library), "x").unwrap();
    let (gone, libraries, left) = clear_one(&folder.0.join("debug"), &Asking { name: "zip".into(), libraries: vec![library.clone()] });
    assert!(gone == 0 && libraries == 0 && left[0].contains("no units kept"), "{left:?}");
    assert!(deps.join(library).exists());
}

/// The profile folder may be a link; what a link below it leads to is not touched.
#[cfg(windows)]
#[test]
fn a_link_below_the_profile_folder_is_not_followed() {
    for linked in ["incremental", "deps", "incremental/game-1a"] {
        let folder = Folder::new(&format!("below-{}", linked.replace('/', "-")));
        let (profile, far) = (folder.made("debug"), folder.made("far"));
        // The far side has the shape a followed link would be cleared by.
        for kept in ["game-1a/x", "libgame-0123456789abcdef.rlib", "x"] {
            let file = far.join(kept);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x").unwrap();
        }
        if linked != "incremental" {
            folder.made("debug/incremental");
        }
        if linked == "deps" {
            folder.made("debug/incremental/game-1a");
        }
        let at = profile.join(linked.replace('/', "\\"));
        assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([&at, &far]).output().unwrap().status.success());
        let (gone, libraries, left) = clear_one(&profile, &Asking { name: "game".into(), libraries: vec!["libgame-0123456789abcdef.rlib".into()] });
        assert!(gone == 0 && libraries == 0 && left[0].contains("link"), "{linked}: {left:?}");
        assert!(far.join("game-1a/x").exists() && far.join("libgame-0123456789abcdef.rlib").exists() && far.join("x").exists(), "{linked}");
    }
}

/// A target folder with a unit and a library of the crate `game`, and what a linker says of it.
struct Game {
    folder: Folder,
    env: kit_base::Env,
}

impl Game {
    fn new(name: &str) -> Game {
        let folder = Folder::new(name);
        let env = kit_base::Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", folder.made("slots").to_str().unwrap())]);
        let game = Game { folder, env };
        game.builds();
        game
    }

    fn library(&self) -> PathBuf {
        self.folder.made("target/debug/deps").join("libgame-0123456789abcdef.rlib")
    }

    fn builds(&self) {
        std::fs::write(self.library(), "x").unwrap();
        std::fs::write(self.folder.made("target/debug/incremental/game-1a").join("unit"), "x").unwrap();
    }

    /// One failed link for each of `asking`.
    fn clears(&self, asking: &[&str]) -> Result<String, String> {
        let target = self.folder.0.join("target");
        let out = target.join("debug\\deps\\game-9.exe".replace('\\', std::path::MAIN_SEPARATOR_STR));
        let link = |by: &&str| format!("error: linking with `lld` failed\n  = note: \"lld\" \"/OUT:{}\"\nlld: error: undefined symbol: anon.0a.7.llvm.9\n>>>   {by}\n", out.display());
        let log: String = asking.iter().map(link).collect();
        let held = Held { objects: target.to_str().unwrap(), scope: &[], began_ms: 1, at: Place { cwd: "", env: &self.env } };
        Stale::of(&log).expect("a stale link").clear(&held)
    }
}

const BY_ITS_PROGRAM: &str = "game-aaaaaaaaaaaaaaaa.x.rcgu.o:(f)";
const BY_ITS_LIBRARY: &str = "libgame-0123456789abcdef.rlib(game-0123456789abcdef.y.rcgu.o):(f)";

/// Its unit tests and a test that links its library can fail in one call.
#[test]
fn a_crate_named_by_its_program_and_by_its_library_is_cleared_of_both_at_once() {
    let game = Game::new("both-ways");
    let said = game.clears(&[BY_ITS_PROGRAM, BY_ITS_LIBRARY]).expect("a clearing");
    assert!(said.contains("1 incremental unit(s) and 1 library of game in") && !game.library().exists(), "{said}");
    game.builds();
    assert!(game.clears(&[BY_ITS_LIBRARY, BY_ITS_PROGRAM]).unwrap_err().contains("was cleared for this before"));
}

#[test]
fn a_library_named_after_the_crate_was_cleared_without_it_still_goes() {
    let game = Game::new("library-later");
    game.clears(&[BY_ITS_PROGRAM]).expect("a clearing");
    assert!(game.library().exists());
    game.builds();
    assert!(game.clears(&[BY_ITS_LIBRARY]).is_ok() && !game.library().exists());
}

#[cfg(windows)]
#[test]
fn a_clearing_that_left_something_behind_is_done_again() {
    use std::os::windows::fs::OpenOptionsExt;
    let game = Game::new("left-behind");
    let unit = game.folder.0.join("target/debug/incremental/game-1a/unit");
    let in_use = File::options().read(true).share_mode(0).open(&unit).unwrap();
    let said = game.clears(&[BY_ITS_LIBRARY]).expect("the library goes");
    assert!(said.contains(" Left: ") && unit.exists(), "{said}");
    drop(in_use);
    assert!(game.clears(&[BY_ITS_LIBRARY]).is_ok() && !unit.exists());
}

#[test]
fn only_a_clearing_asks_for_another_run() {
    let said = |rest: &str| format!("x\n[build-budget] {FAILED}: {rest}\ny\n");
    assert!(asks_again(&said(&format!("Cleared 1. {SEND_AGAIN}"))));
    assert!(!asks_again(&said("nothing was cleared: another cargo uses it.")));
    assert!(!asks_again(&format!("a program says {SEND_AGAIN}")));
}
