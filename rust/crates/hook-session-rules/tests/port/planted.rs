//! A folder a repository's own content points git at, holding a config that names a program: git must not run there.
//! The program is a shell line that writes a marker file.

use std::path::Path;

use hook_session_rules::framework_pin::state::read_pin_state;
use hook_session_rules::framework_pin::submodule::submodule_path;
use hook_session_rules::live_sessions::foreign_dirty;
use hook_session_rules::prior_work::{prior_work, prior_work_lines, Query};
use kit_store::frameworks::frameworks::Framework;
use kit_store::turn_state::TurnStore;

use crate::support::{env_in, git, repo, TempDir, NOW_MS};

struct Fixture {
    dir: TempDir,
    consumer: String,
    marker: String,
}

/// A consumer with one ordinary submodule and one nested one, each holding an untracked source file.
fn consumer(name: &str) -> Fixture {
    let dir = TempDir::new(name);
    let source = repo(&dir.path("elsewhere/source")).replace('\\', "/");
    let consumer = dir.path("dev/consumer");
    std::fs::create_dir_all(&consumer).expect("fixture");
    git(&consumer, &["init", "-q"]);
    git(&consumer, &["submodule", "add", "-q", &source, "rapid-game"]);
    git(&consumer, &["submodule", "add", "-q", &source, "vendor/lib"]);
    git(&consumer, &["commit", "-q", "-m", "pin"]);
    dir.write("dev/consumer/rapid-game/new.rs", "n");
    dir.write("dev/consumer/vendor/lib/deep.rs", "n");
    let marker = dir.path("ran").replace('\\', "/");
    Fixture { dir, consumer, marker }
}

impl Fixture {
    /// A repository at `at` whose own config runs the marker line whenever git reads its index.
    fn plant(&self, at: &str) -> String {
        let folder = repo(&self.dir.path(at));
        git(&folder, &["config", "core.fsmonitor", &format!("echo ran > '{}'; false", self.marker)]);
        folder
    }

    fn ran(&self) -> bool {
        Path::new(&self.marker).exists()
    }

    /// Proves the plant fires under plain git, then clears the marker.
    fn control(&self, cwd: &str) {
        git(cwd, &["status", "--porcelain"]);
        assert!(self.ran(), "the planted line does not fire, so the test proves nothing");
        std::fs::remove_file(&self.marker).expect("the marker this test made");
    }

    fn declare(&self, path: &str) {
        let file = self.dir.path("dev/consumer/.gitmodules");
        let text = std::fs::read_to_string(&file).expect("fixture");
        std::fs::write(&file, format!("{text}[submodule \"x-{path}\"]\n\tpath = {path}\n\turl = x\n")).expect("fixture");
    }
}

#[test]
fn a_planted_submodule_folder_is_not_run_and_an_ordinary_one_still_reads() {
    let fixture = consumer("planted-prior");
    let env = env_in(&fixture.dir);
    let planted = fixture.plant("dev/consumer/planted");
    let outside = fixture.plant("dev/outside");
    fixture.declare("planted");
    fixture.declare("../outside");
    fixture.control(&planted);
    fixture.control(&outside);

    let found = prior_work(&fixture.consumer, &Query { paths: &[], min_age_ms: 0.0, now_ms: NOW_MS * 2 }, &env);
    assert!(!fixture.ran(), "git ran in a planted folder");
    let untracked: Vec<&str> = found.untracked.iter().map(|u| u.path.as_str()).collect();
    assert!(untracked.contains(&"rapid-game/new.rs") && untracked.contains(&"vendor/lib/deep.rs"), "{untracked:?}");
    assert!(!untracked.iter().any(|p| p.starts_with("planted/") || p.starts_with("..")), "{untracked:?}");
    let unread: Vec<&str> = found.unread.iter().filter_map(|line| line.split(':').next()).collect();
    assert_eq!(unread, ["planted", "../outside"]);
    assert!(prior_work_lines(&found, 8).iter().any(|line| line.starts_with("  not read: planted:")));

    for name in ["planted", "../outside"] {
        let pin = read_pin_state(&fixture.consumer, name, false, &env);
        assert!(pin.unverified && pin.tree.head.is_empty(), "{name}: {pin:?}");
    }
    assert!(!fixture.ran(), "the pin reader ran git in a planted folder");
    let ordinary = read_pin_state(&fixture.consumer, "rapid-game", false, &env);
    assert!(!ordinary.unverified && !ordinary.unread && !ordinary.tree.head.is_empty(), "{ordinary:?}");
    assert_eq!(ordinary.tree.untracked, ["new.rs"]);

    let escaping = Framework { submodule: Some("outside".to_string()), ..Framework::default() };
    assert_eq!(submodule_path(&fixture.consumer, &escaping), None, "a declared path leaving the tree");
}

#[test]
fn status_enters_only_submodules_that_pass_at_any_depth() {
    let fixture = consumer("planted-status");
    let env = env_in(&fixture.dir);
    let turns = TurnStore { dir: fixture.dir.path("turns"), uid: None, dry_run: false };
    let dirty = foreign_dirty(&fixture.consumer, &turns, &env).expect("git answers");
    assert!(dirty.iter().any(|p| p == "rapid-game"), "a verified submodule's work still shows: {dirty:?}");

    let nested = fixture.plant("dev/consumer/rapid-game/inner");
    git(&fixture.dir.path("dev/consumer/rapid-game"), &["add", "inner"]);
    fixture.control(&fixture.consumer);
    let dirty = foreign_dirty(&fixture.consumer, &turns, &env).expect("git answers");
    assert!(!fixture.ran(), "status ran in a planted folder under {nested}: {dirty:?}");

    let top = fixture.plant("dev/consumer/top");
    git(&fixture.consumer, &["add", "top"]);
    fixture.control(&fixture.consumer);
    let dirty = foreign_dirty(&fixture.consumer, &turns, &env).expect("git answers");
    assert!(!fixture.ran(), "status ran in {top}: {dirty:?}");
    assert!(dirty.iter().any(|p| p == "top"), "the added link itself still shows: {dirty:?}");
}
