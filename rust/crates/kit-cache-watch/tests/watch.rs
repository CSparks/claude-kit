//! The watcher against real folders, the real JavaScript hydrate and a small database.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kit_base::Env;
use kit_cache_watch::{start, Watch};
use kit_store::cache::{front_held, is_indexed, items, Query};

const SETTLE: Duration = Duration::from_millis(1_500);
const PATIENCE: Duration = Duration::from_secs(20);

struct Machine {
    home: PathBuf,
    env: Env,
    kit_root: String,
}

impl Machine {
    fn new(name: &str) -> Machine {
        let home = std::env::temp_dir().join(format!("kit-cache-watch-{name}-{}", std::process::id()));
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

/// A folder link as a project's `.ai` into the data repo is made: a junction on Windows.
fn link(at: &Path, to: &Path) {
    #[cfg(windows)]
    let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().expect("mklink").status.success();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(to, at).is_ok();
    assert!(made, "a link at {}", at.display());
}

#[test]
fn moved_items_and_a_store_reached_through_a_link_are_followed() {
    let machine = Machine::new("links");
    for (name, key) in [("zz", "MZ"), ("yy", "MY")] {
        machine.write(name, "config.yml", &format!("ids:\n  key: {key}\n"));
    }
    // `jj` keeps its store in a data folder and reaches it through a link.
    let data = machine.home.join("data").join("jj");
    fs::create_dir_all(data.join("tickets")).expect("data");
    fs::write(data.join("config.yml"), "ids:\n  key: MJ\n").expect("config");
    fs::create_dir_all(machine.home.join("jj")).expect("project");
    link(&machine.home.join("jj").join(".ai"), &data);
    machine.ticket("zz", "MZ-T1", "todo");
    machine.ticket("zz", "MZ-T2", "todo");
    machine.ticket("yy", "MY-T1", "todo");
    machine.ticket("jj", "MJ-T1", "todo");
    machine.register(&["zz", "yy", "jj"]);
    let _watch = start(&machine.env, &machine.kit_root);
    machine.becomes("MZ", &["MZ-T1 todo", "MZ-T2 todo"]);
    machine.becomes("MJ", &["MJ-T1 todo"]);

    // Written by the data folder's own path, as a sync of the data repo writes.
    fs::write(data.join("tickets/MJ-T1-a.md"), "---\nid: MJ-T1\nstatus: review\n---\n").expect("write");
    machine.becomes("MJ", &["MJ-T1 review"]);

    // Moved from one project to another, as `t move` does it: written under the new key, then gone from the old store.
    machine.ticket("yy", "MY-T2", "todo");
    fs::remove_file(machine.home.join("zz").join(".ai").join("tickets").join("MZ-T2-a.md")).expect("moved");
    machine.becomes("MZ", &["MZ-T1 todo"]);
    machine.becomes("MY", &["MY-T1 todo", "MY-T2 todo"]);
}

/// Three programs at most.
#[test]
fn what_changed_while_no_service_ran_is_read_at_the_next_start() {
    let machine = Machine::new("between");
    machine.write("zz", "config.yml", "ids:\n  key: ZB\n");
    for id in ["ZB-T1", "ZB-T2", "ZB-T3"] {
        machine.ticket("zz", id, "todo");
    }
    machine.register(&["zz"]);
    let watch = start(&machine.env, &machine.kit_root);
    machine.becomes("ZB", &["ZB-T1 todo", "ZB-T2 todo", "ZB-T3 todo"]);
    settled(&watch);
    watch.stop();

    let tickets = machine.home.join("zz/.ai/tickets");
    fs::remove_file(tickets.join("ZB-T1-a.md")).expect("removed");
    fs::create_dir_all(tickets.join("archive")).expect("archive");
    fs::rename(tickets.join("ZB-T2-a.md"), tickets.join("archive/ZB-T2-a.md")).expect("moved");
    machine.ticket("zz", "ZB-T3", "review");
    machine.ticket("zz", "ZB-T4", "todo");
    // The stopped watcher may still take the change a notice had queued, never a new one.
    let _watch = start(&machine.env, &machine.kit_root);
    machine.becomes("ZB", &["ZB-T3 review", "ZB-T4 todo", "ZB-T2 todo"]);
}

/// Five programs at most.
#[test]
fn a_moved_archive_and_a_changed_project_key_are_followed() {
    let machine = Machine::new("whole");
    machine.write("zz", "config.yml", "ids:\n  key: ZK\n");
    machine.ticket("zz", "ZK-T1", "todo");
    let aside = machine.home.join("aside");
    fs::create_dir_all(&aside).expect("a folder");
    fs::write(aside.join("ZK-T2-a.md"), "---\nid: ZK-T2\nstatus: done\n---\n").expect("write");
    machine.register(&["zz"]);
    let _watch = start(&machine.env, &machine.kit_root);
    machine.becomes("ZK", &["ZK-T1 todo"]);

    let archive = machine.home.join("zz/.ai/tickets/archive");
    fs::rename(&aside, &archive).expect("moved in");
    machine.becomes("ZK", &["ZK-T1 todo", "ZK-T2 done"]);
    fs::rename(&archive, &aside).expect("moved out");
    machine.becomes("ZK", &["ZK-T1 todo"]);

    // An item keeps the project of its id; the files are held under the new key.
    machine.write("zz", "config.yml", "ids:\n  key: ZL\n");
    let until = Instant::now() + PATIENCE;
    while is_indexed(&machine.env, "ZL") != Ok(true) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(is_indexed(&machine.env, "ZL"), Ok(true));
}

/// The kit's scripts of a version that keeps no frontmatter, with no store of their own.
fn older_kit(machine: &Machine) -> String {
    let older = machine.home.join("older");
    fs::create_dir_all(&older).expect("a folder");
    let ran = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).current_dir(&older).status().expect(program).success();
    assert!(ran("git", &["-C", &machine.kit_root, "archive", "-o", &machine.home.join("older.tar").to_string_lossy(), "b6c74b07", "scripts", "hooks", "package.json"]));
    assert!(ran("tar", &["-xf", "../older.tar"]));
    older.to_string_lossy().into_owned()
}

#[test]
fn what_an_older_kit_version_left_out_is_read_in_the_background() {
    let machine = Machine::new("older");
    let older = older_kit(&machine);
    machine.write("zz", "config.yml", "ids:\n  key: ZO\n");
    machine.ticket("zz", "ZO-T1", "todo");
    machine.register(&["zz"]);
    let watch = start(&machine.env, &older);
    machine.becomes("ZO", &["ZO-T1 todo"]);
    watch.stop();
    let held = || front_held(&machine.env, "ZO", "tickets/ZO-T1-a.md") == Ok(true);
    assert!(!held());

    let _watch = start(&machine.env, &machine.kit_root);
    let until = Instant::now() + 3 * PATIENCE;
    while !held() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(held());
    machine.becomes("ZO", &["ZO-T1 todo"]);
}

/// As a checkout that is deleted and cloned again, and one that is moved aside for another.
#[test]
fn a_store_folder_that_is_replaced_is_followed() {
    let machine = Machine::new("replaced");
    machine.write("zz", "config.yml", "ids:\n  key: ZR\n");
    machine.ticket("zz", "ZR-T1", "todo");
    machine.register(&["zz"]);
    let _watch = start(&machine.env, &machine.kit_root);
    machine.becomes("ZR", &["ZR-T1 todo"]);
    let store = machine.home.join("zz/.ai");

    fs::remove_dir_all(&store).expect("removed");
    std::thread::sleep(SETTLE);
    machine.write("zz", "config.yml", "ids:\n  key: ZR\n");
    machine.ticket("zz", "ZR-T2", "todo");
    machine.becomes("ZR", &["ZR-T2 todo"]);
    machine.ticket("zz", "ZR-T2", "review");
    machine.becomes("ZR", &["ZR-T2 review"]);

    fs::rename(&store, machine.home.join("aside")).expect("moved");
    machine.write("zz", "config.yml", "ids:\n  key: ZR\n");
    machine.ticket("zz", "ZR-T3", "todo");
    machine.becomes("ZR", &["ZR-T3 todo"]);
    machine.ticket("zz", "ZR-T3", "review");
    machine.becomes("ZR", &["ZR-T3 review"]);
}

#[test]
fn the_database_follows_the_files() {
    let machine = Machine::new("files");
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
