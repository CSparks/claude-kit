//! Of the edits of one clean file judged at once, one is admitted; its claim stands before its write shows (KIT-T2566).

mod game;

use std::process::Command;
use std::sync::Barrier;
use std::thread;

use game::{Crate, LONG_MS, SESSION, WAITERS};
use hook_core::Check;
use hook_holder_beat::CHECK;

/// A crate whose files are committed, so none shows a change until an edit is written.
fn committed(label: &str) -> Crate {
    let game = Crate::new(label);
    let repo = game.temp.path("repo");
    for args in [&["add", "-A"][..], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "seed"]] {
        assert!(Command::new("git").args(args).current_dir(&repo).status().unwrap().success());
    }
    game
}

#[test]
fn a_file_admitted_to_one_writer_is_refused_to_the_next_before_the_write_shows() {
    let game = committed("one-writer-clean");
    for file in ["src/f0.rs", "README.md"] {
        assert_eq!(game.edit("a", file, LONG_MS).refusal, None);
        let text = game.edit("b", file, LONG_MS).refusal.expect("a's write is on its way");
        assert!(text.contains("agent a") && text.contains("claims --done \"") && text.contains(&format!("/{file}\"")), "{text}");
        assert_eq!(game.edit("a", file, LONG_MS).refusal, None, "its own file stays its own");
    }
}

#[test]
fn an_edit_that_never_lands_holds_nothing() {
    let game = committed("one-writer-dropped");
    let call = game.call(SESSION, "a", "src/f0.rs", LONG_MS);
    assert_eq!(CHECK.run(&call).unwrap().refusal, None);
    CHECK.call_refused(&call);
    assert_eq!(game.edit("b", "src/f0.rs", LONG_MS).refusal, None, "another check refused a's edit");
}

#[test]
fn writers_judged_at_once_get_one_admission() {
    let game = committed("one-writer-race");
    let agents = ["a", "b", "c", "d"];
    for n in 0..WAITERS {
        let file = format!("src/f{n}.rs");
        let start = Barrier::new(agents.len());
        let admitted = thread::scope(|scope| {
            let edits = agents.map(|agent| {
                let (game, file, start) = (&game, &file, &start);
                scope.spawn(move || {
                    let call = game.call(SESSION, agent, file, LONG_MS);
                    start.wait();
                    CHECK.run(&call).unwrap().refusal.is_none()
                })
            });
            edits.into_iter().filter_map(|edit| edit.join().unwrap().then_some(())).count()
        });
        assert_eq!(admitted, 1, "{file}");
    }
}
