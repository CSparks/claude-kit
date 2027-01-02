//! An edit refused at the wait limit keeps its place by its first ask until its writer lands it, gives it up, or stops
//! resending.

use serde_json::json;

use super::build_slot_dir::{queue_dir, slot_dir};
use super::build_write_hold::{is_queued_ahead, note_edit_landed, note_refused_edit, HoldContext};
use super::edit_place::PLACE_S;
use super::iso_time::iso_string;
use super::write_window::{blocking_windows, settle_windows, withdraw_window, Place, REFUSED_WINDOW_S};
use crate::lock::hostname;
use crate::scratch::Scratch;
use kit_base::Env;

const FIRST: i64 = 1_800_000_000_000;
const SECOND: i64 = 1000;
/// When the first try is refused, and when the writer sends it again.
const REFUSED: i64 = FIRST + 240 * SECOND;
const RESENT: i64 = REFUSED + 35 * SECOND;

struct Game {
    /// Holds the folder until the test ends.
    _dir: Scratch,
    env: Env,
    root: String,
    game: String,
    file: String,
}

impl Game {
    fn new(name: &str) -> Game {
        let dir = Scratch::new(name);
        let env = Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", dir.root().as_str())]);
        let (root, game, file) = (dir.root(), dir.path("game"), dir.path("game/src/lib.rs"));
        Game { _dir: dir, env, root, game, file }
    }

    fn at(&self, now_ms: i64) -> HoldContext<'_> {
        HoldContext { cwd: &self.root, env: &self.env, kit_root: &self.root, now_ms, unreachable: &|_| false }
    }

    fn place(&self) -> Place<'_> {
        Place { cwd: &self.root, env: &self.env }
    }

    fn refused(&self, now_ms: i64) {
        note_refused_edit(&self.file, "s|a", self.at(now_ms));
    }

    /// Whether a build of the crate that asked at `asked` is held at `now`.
    fn parks(&self, asked: i64, now: i64) -> bool {
        !blocking_windows(&[&self.game], "s|b", asked, now, self.place()).unwrap().is_empty()
    }

    fn queued(&self, asked: i64) {
        let queue = queue_dir(&slot_dir(&self.env));
        std::fs::create_dir_all(&queue).unwrap();
        let ticket = json!({ "pid": std::process::id(), "host": hostname(), "writer": "s|b", "ts": iso_string(asked), "scope": [self.game] });
        std::fs::write(format!("{queue}/{asked}-1-b"), ticket.to_string()).unwrap();
    }
}

#[test]
fn a_resend_keeps_the_place_of_the_first_ask() {
    let game = Game::new("place-resend");
    game.refused(FIRST);
    game.refused(REFUSED);
    let between = REFUSED + 10 * SECOND;
    game.refused(RESENT);
    assert!(game.parks(between, RESENT + SECOND), "a build that asked after the first try waits for the resend");
    assert!(!game.parks(FIRST - SECOND, RESENT + SECOND), "one that asked before the first try does not");
}

#[test]
fn a_resend_counts_as_queued_ahead_only_the_builds_of_before_the_first_ask() {
    let game = Game::new("place-ahead");
    game.refused(FIRST);
    game.queued(REFUSED);
    let first_ask = note_refused_edit(&game.file, "s|a", game.at(RESENT));
    assert_eq!(first_ask, FIRST);
    assert!(!is_queued_ahead(&game.file, "-", first_ask, game.at(RESENT)).unwrap());
    game.queued(FIRST - SECOND);
    assert!(is_queued_ahead(&game.file, "-", first_ask, game.at(RESENT)).unwrap());
}

#[test]
fn a_writer_that_keeps_resending_keeps_its_first_place() {
    let game = Game::new("place-chain");
    game.refused(FIRST);
    for after in [240, 515, 790, 1065] {
        assert_eq!(note_refused_edit(&game.file, "s|a", game.at(FIRST + after * SECOND)), FIRST, "{after}");
    }
    assert!(game.parks(FIRST + 300 * SECOND, FIRST + 1066 * SECOND));
}

#[test]
fn a_writer_that_does_not_resend_holds_no_build() {
    let game = Game::new("place-gone");
    game.refused(FIRST);
    let after = FIRST + (REFUSED_WINDOW_S as i64 + 1) * SECOND;
    assert!(!game.parks(after, after));
    assert!(!game.parks(FIRST, after), "nor one that had parked for it");
}

#[test]
fn a_place_lapses_and_a_landed_or_withdrawn_edit_leaves_none() {
    let game = Game::new("place-end");
    let later = |name: &str, end: &dyn Fn()| {
        game.refused(FIRST);
        end();
        assert_eq!(note_refused_edit(&game.file, "s|a", game.at(RESENT)), RESENT, "{name}");
        settle_windows(&game.file, "s|a", 0, RESENT, game.place()).unwrap();
    };
    later("landed", &|| note_edit_landed(&game.file, "s|a", game.at(FIRST + SECOND)).unwrap());
    later("withdrawn", &|| withdraw_window(&game.file, "s|a", FIRST + SECOND, game.place()).unwrap());
    game.refused(FIRST);
    let late = FIRST + PLACE_S as i64 * SECOND;
    assert_eq!(note_refused_edit(&game.file, "s|a", game.at(late)), late, "lapsed");
}
