//! The generated views of a small store, the links the rebuild completes and what it refuses. Starts no program.

use std::fs;
use std::path::PathBuf;

use kit_base::Env;
use kit_store::board::rebuild;

struct Store {
    home: PathBuf,
    env: Env,
}

impl Store {
    fn new(name: &str) -> Store {
        let home = std::env::temp_dir().join(format!("kit-board-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".ai/tickets/archive")).expect("a store");
        let text = |rel: &str| home.join(rel).to_string_lossy().into_owned();
        fs::write(home.join("registry.json"), format!("{{\"projects\":{{\"zz\":{home:?}}}}}")).expect("registry");
        fs::write(home.join(".ai/config.yml"), "ids:\n  key: ZZ\nroadmap_mode: generated\n").expect("config");
        let env = Env::from_pairs([
            ("CLAUDE_KIT_REGISTRY", text("registry.json").as_str()),
            ("CLAUDE_KIT_DB", text("cache/w.db").as_str()),
            ("CLAUDE_KIT_CACHE_DIR", text("cache").as_str()),
        ]);
        Store { home, env }
    }

    fn write(&self, name: &str, lines: &str) {
        let id = name.rsplit('/').next().unwrap_or(name);
        fs::write(self.home.join(".ai/tickets").join(format!("{name}.md")), format!("---\nid: {id}\n{lines}\n---\n\nBody\n")).expect("write");
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.home.join(".ai").join(rel)).expect("a view")
    }

    fn rebuild(&self) -> Result<Vec<String>, String> {
        let root = self.home.to_string_lossy();
        rebuild(&self.env, &self.home.join("kit").to_string_lossy(), &root).map(|done| done.changed)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn the_views_group_tickets_and_chain_their_links() {
    let store = Store::new("views");
    store.write("ZZ-T1", "title: One\ntype: bug\nstatus: todo\npriority: low\naka: [OLD-1]");
    store.write("ZZ-T2", "title: Two\ntype: bug\nstatus: doing\npriority: high\nparent: ZZ-T1\nmilestone: M1\nregressed_from: ZZ-T1\ncausing_commit: abc1234");
    store.write("ZZ-T3", "title: Three\nstatus: superseded\nsuperseded_by: ZZ-T4");
    store.write("archive/ZZ-T4", "title: Four\nstatus: done\nsupersedes: ZZ-T3");
    store.rebuild().expect("rebuilt");
    let board = store.read("tickets/INDEX.md");
    let wanted = "## Active (2)\n| id | type | status | priority | title |\n| --- | --- | --- | --- | --- |\n\
        | ZZ-T1 | bug | todo | low | One · was OLD-1 |\n|  | | | | ↳ children: ZZ-T2 |\n| ZZ-T2 | bug | doing | high | Two ↳ ZZ-T1 |\n\n\
        ## Superseded (1)\n| id | status | title | superseded by |\n| --- | --- | --- | --- |\n| ZZ-T3 | superseded | Three | ZZ-T4 |\n\n\
        ## Archived (1)\n| id | type | status | priority | title |\n| --- | --- | --- | --- | --- |\n| ZZ-T4 | — | done | — | Four |\n";
    assert!(board.ends_with(wanted), "{board}");
    assert!(store.read("REGRESSIONS.md").ends_with("\n\n- **ZZ-T1**  →  **ZZ-T2** (caused by abc1234)  · 2 occurrence(s)\n"));
    assert!(store.read("SUPERSEDED.md").ends_with("\n\n- **ZZ-T3**  →  **ZZ-T4**  · 1 superseded\n"));
    assert!(store.read("ROADMAP.md").ends_with("# Roadmap\n\n## M1\n1. ZZ-T2 — Two (doing)\n\n## Backlog (priority order)\n- ZZ-T1 — One (low)\n"));
}

#[test]
fn a_link_on_one_side_is_completed_and_one_title_is_one_ticket() {
    let store = Store::new("links");
    store.write("ZZ-T1", "title: The old one\nstatus: todo");
    store.write("ZZ-T2", "title: The new one\nstatus: todo\nsupersedes: ZZ-T1");
    store.write("ZZ-T3", "title: Login loops, again!\nstatus: todo");
    store.write("ZZ-T10", "title: login loops again\nstatus: doing\nsuperseded_by:   # the one that retired it");
    let changed = store.rebuild().expect("rebuilt");
    assert_eq!(changed.len(), 5, "{changed:?}");
    assert!(changed[0].starts_with("auto-dedup: ZZ-T3 supersedes ZZ-T10 "), "the lower number stays: {changed:?}");
    assert!(store.read("tickets/ZZ-T1.md").contains("status: superseded\nsuperseded_by: ZZ-T2\n---"));
    assert!(store.read("tickets/ZZ-T10.md").contains("status: superseded\nsuperseded_by: ZZ-T3\n---"));
    assert_eq!(store.rebuild().expect("again"), Vec::<String>::new());
}

#[test]
fn two_files_with_one_id_stop_the_rebuild() {
    let store = Store::new("shared");
    store.write("ZZ-T1", "title: One");
    fs::write(store.home.join(".ai/tickets/ZZ-T1-copy.md"), "---\nid: ZZ-T1\ntitle: Copy\n---\n").expect("write");
    let why = store.rebuild().expect_err("refused");
    assert!(why.starts_with("index-tickets: DUPLICATE ticket id(s): ZZ-T1."), "{why}");
    assert!(!store.home.join(".ai/tickets/INDEX.md").exists());
}
