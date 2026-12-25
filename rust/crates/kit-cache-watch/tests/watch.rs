//! The watcher against real folders, the real JavaScript hydrate and a small database.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kit_base::Env;
use kit_cache_watch::{start, Watch};
use kit_store::cache::{items, Query};

const SETTLE: Duration = Duration::from_millis(1_500);
const PATIENCE: Duration = Duration::from_secs(20);

struct Machine {
    home: PathBuf,
    env: Env,
    kit_root: String,
}

impl Machine {
    fn new() -> Machine {
        let home = std::env::temp_dir().join(format!("kit-cache-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).expect("home");
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_REGISTRY", &text(&home.join("registry.json")));
        env.set("CLAUDE_KIT_DB", &text(&home.join("cache/db.sqlite")));
        // The real checkout, whose scripts run; its own store is read into the fixture's database with the others.
        let kit_root = text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."));
        Machine { home, env, kit_root }
    }

    fn register(&self, names: &[&str]) {
        let projects: Vec<String> = names.iter().map(|n| format!("\"{n}\":{:?}", self.home.join(n).to_string_lossy())).collect();
        fs::write(self.home.join("registry.json"), format!("{{\"projects\":{{{}}}}}", projects.join(","))).expect("registry");
    }

    fn write(&self, project: &str, rel: &str, text: &str) {
        let file = self.home.join(project).join(".ai").join(rel);
        fs::create_dir_all(file.parent().expect("parent")).expect("folders");
        fs::write(file, text).expect("write");
    }

    fn ticket(&self, project: &str, id: &str, status: &str) {
        self.write(project, &format!("tickets/{id}-a.md"), &format!("---\nid: {id}\nstatus: {status}\n---\n"));
    }

    /// `id status` of every item of a project the database holds.
    fn held(&self, scope: &str) -> Vec<String> {
        let query = Query { scope, ..Query::default() };
        items(&self.env, &query).map(|found| found.iter().map(|i| format!("{} {}", i.id, i.status)).collect()).unwrap_or_default()
    }

    fn becomes(&self, scope: &str, wanted: &[&str]) {
        let until = Instant::now() + PATIENCE;
        while self.held(scope) != wanted && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(self.held(scope), wanted);
    }
}

fn settled(watch: &Watch) -> usize {
    std::thread::sleep(SETTLE);
    watch.runs()
}

#[test]
fn the_database_follows_the_files() {
    let machine = Machine::new();
    machine.write("zz", "config.yml", "ids:\n  key: ZZ\n");
    machine.register(&["zz"]);
    // Written while nothing watched: the comparison at start reads it.
    machine.ticket("zz", "ZZ-T1", "todo");
    let watch = start(&machine.env, &machine.kit_root);
    machine.becomes("ZZ", &["ZZ-T1 todo"]);

    machine.ticket("zz", "ZZ-T1", "review");
    machine.becomes("ZZ", &["ZZ-T1 review"]);
    let before = settled(&watch);
    for i in 0..100 {
        machine.ticket("zz", &format!("ZZ-T{}", 100 + i), "todo");
    }
    let deadline = Instant::now() + PATIENCE;
    while machine.held("ZZ").len() != 101 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(machine.held("ZZ").len(), 101);
    let burst = settled(&watch) - before;
    assert!(burst <= 2, "{burst} refreshes for one burst of 100 files");

    // Rewriting the same bytes changes the time, so only an untouched file is free: views and other files are.
    let before = settled(&watch);
    machine.write("zz", "tickets/INDEX.md", "view");
    machine.write("zz", ".cache/x.md", "local");
    machine.write("zz", "SESSION.md", "anchor");
    assert_eq!(settled(&watch), before, "no refresh for files that are no items, and none set off by a refresh");

    // Renamed to the archive, and deleted.
    let tickets = machine.home.join("zz/.ai/tickets");
    fs::create_dir_all(tickets.join("archive")).expect("archive");
    fs::rename(tickets.join("ZZ-T1-a.md"), tickets.join("archive/ZZ-T1-a.md")).expect("moved");
    for i in 0..100 {
        fs::remove_file(tickets.join(format!("ZZ-T{}-a.md", 100 + i))).expect("removed");
    }
    machine.becomes("ZZ", &["ZZ-T1 review"]);

    // A project registered while running.
    machine.write("yy", "config.yml", "ids:\n  key: YY\n");
    machine.ticket("yy", "YY-T1", "doing");
    machine.register(&["zz", "yy"]);
    machine.becomes("YY", &["YY-T1 doing"]);
    machine.ticket("yy", "YY-T1", "done");
    machine.becomes("YY", &["YY-T1 done"]);
}
