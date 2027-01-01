//! A link that fails on a symbol only stale units can ask for clears what was kept of its crates, so the same command sent
//! again compiles them anew (KIT-T2717).
#![cfg(windows)]

mod support;

use std::process::Output;

use support::Fixture;

/// A symbol as the compiler names its own constants, which no object defines.
const ASKS: &str = "extern \"C\" {\n    #[link_name = \"anon.0a1b.7.llvm.99\"]\n    fn kept() -> u32;\n}\n\npub fn one() -> u32 {\n    unsafe { kept() }\n}\n";

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_link_that_failed_on_stale_units_has_the_library_compiled_anew() {
    let at = Fixture::new("stale-link", 4);
    let game = at.game();
    at.write("game/src/lib.rs", ASKS);
    let test = || at.rust(&game, &["test", "--test", "aim"]).output().unwrap();
    let kept = |folder: &str, start: &str| at.names_in(&format!("game/target/debug/{folder}")).iter().filter(|name| name.starts_with(start)).count();

    let failed = test();
    assert_eq!(failed.status.code(), Some(101), "{}", said(&failed));
    assert!(said(&failed).contains("the sources compile, the units kept from earlier builds are stale. Cleared"), "{}", said(&failed));
    assert_eq!((kept("incremental", "game-"), kept("incremental", "aim-")), (0, 0));
    assert!(at.names_in("game/target/debug/deps").iter().all(|name| !(name.starts_with("libgame-") && name.ends_with(".rlib"))));
    assert!(said(&test()).contains("Compiling game v0.1.0"), "the library is not taken for fresh");
    // A symbol the sources ask for is their own fault, and what was built stays.
    at.write("game/src/lib.rs", &ASKS.replace("anon.0a1b.7.llvm.99", "never_defined"));
    let failed = test();
    assert!(said(&failed).contains("never_defined") && !said(&failed).contains("are stale"), "{}", said(&failed));
    assert!(kept("incremental", "game-") > 0);
}
