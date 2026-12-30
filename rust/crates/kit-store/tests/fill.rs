//! The fill of the work-item database from store files: named files only, ids two files claim, damage, locks and the
//! guard of the machine's database. Starts no program.

use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use kit_base::Env;
use kit_store::cache::fill::{fill_fronts, hydrate, is_registered, Failure, Filled, Wanted, FAILED_MARK};
use rusqlite::Connection;

struct Machine {
    home: PathBuf,
    env: Env,
}

impl Machine {
    /// One registered project `zz` with the key ZZ.
    fn new(name: &str) -> Machine {
        let home = std::env::temp_dir().join(format!("kit-fill-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).expect("home");
        let text = |rel: &str| home.join(rel).to_string_lossy().into_owned();
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", text("registry.json").as_str())]);
        fs::write(home.join("registry.json"), format!("{{\"projects\":{{\"zz\":{:?}}}}}", home.join("zz"))).expect("registry");
        let machine = Machine { home, env };
        machine.write("zz", "config.yml", "ids:\n  key: ZZ\n");
        machine
    }

    fn write(&self, project: &str, rel: &str, text: &str) -> String {
        let file = self.home.join(project).join(".ai").join(rel);
        fs::create_dir_all(file.parent().expect("parent")).expect("folders");
        fs::write(&file, text).expect("write");
        file.to_string_lossy().into_owned()
    }

    fn kit(&self) -> String {
        self.home.join("kit").to_string_lossy().into_owned()
    }

    fn db(&self) -> PathBuf {
        self.home.join("claude-kit-cache").join("workflow.db")
    }

    fn fill(&self, wanted: Wanted) -> Result<(usize, usize), Failure> {
        match hydrate(&self.env, &self.kit(), &wanted)? {
            Filled::Level { reparsed, deleted, .. } => Ok((reparsed, deleted)),
            Filled::Unregistered => panic!("a registered project"),
        }
    }

    fn fill_files(&self, files: &[&str]) -> (usize, usize) {
        let files: Vec<String> = files.iter().map(|file| (*file).to_string()).collect();
        self.fill(Wanted { files: Some(&files), ..Wanted::default() }).expect("a fill")
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        let db = Connection::open(self.db()).expect("a database");
        let mut statement = db.prepare(sql).expect("a query");
        let rows = statement.query_map([], |row| row.get(0)).expect("rows");
        rows.collect::<Result<_, _>>().expect("text")
    }

    fn statuses(&self) -> Vec<String> {
        self.rows("SELECT id || ' ' || status || ' ' || file FROM items WHERE scope = 'ZZ' ORDER BY id")
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn ticket(id: &str, status: &str) -> String {
    format!("---\nid: {id}\nstatus: {status}\ntitle: {id}\n---\n")
}

fn remove(file: &str) {
    fs::remove_file(file).expect("removed");
}

#[test]
fn named_files_only_are_read_moved_and_dropped() {
    let machine = Machine::new("named");
    let one = machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    assert_eq!(machine.fill(Wanted::default()).expect("built"), (1, 0));
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "review"));
    let two = machine.write("zz", "tickets/ZZ-T2-b.md", &ticket("ZZ-T2", "todo"));
    let index = machine.write("zz", "tickets/INDEX.md", "view");
    assert_eq!(machine.fill_files(&[&one, &index, "outside.md"]), (1, 0), "the unnamed new one stays unread");
    assert_eq!(machine.statuses(), ["ZZ-T1 review tickets/ZZ-T1-a.md"]);
    assert_eq!(machine.fill_files(&[&one]), (0, 0));

    let moved = machine.write("zz", "tickets/archive/ZZ-T1-a.md", &ticket("ZZ-T1", "review"));
    remove(&one);
    machine.fill_files(&[&one, &moved, &two]);
    assert_eq!(machine.statuses(), ["ZZ-T1 review tickets/archive/ZZ-T1-a.md", "ZZ-T2 todo tickets/ZZ-T2-b.md"]);
    remove(&two);
    assert_eq!(machine.fill_files(&[&two]), (0, 1));
    assert_eq!(machine.statuses(), ["ZZ-T1 review tickets/archive/ZZ-T1-a.md"]);
}

#[test]
fn an_id_two_files_claim_goes_back_to_the_one_left() {
    let machine = Machine::new("claims");
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "review"));
    machine.fill(Wanted::default()).expect("built");
    let copy = machine.write("zz", "tickets/ZZ-T1-a - Copy.md", &ticket("ZZ-T1", "doing"));
    machine.fill_files(&[&copy]);
    assert_eq!(machine.statuses(), ["ZZ-T1 doing tickets/ZZ-T1-a - Copy.md"]);
    assert_eq!(machine.fill(Wanted::default()).expect("level"), (0, 0), "the two do not take turns");
    machine.write("zz", "tickets/ZZ-T1-a - Copy.md", &ticket("ZZ-T17", "todo"));
    machine.fill_files(&[&copy]);
    assert_eq!(machine.statuses(), ["ZZ-T1 review tickets/ZZ-T1-a.md", "ZZ-T17 todo tickets/ZZ-T1-a - Copy.md"]);
}

#[test]
fn one_store_neither_replaces_nor_drops_the_item_of_another() {
    let machine = Machine::new("two-stores");
    let projects = format!("{{\"projects\":{{\"aa\":{:?},\"zz\":{:?}}}}}", machine.home.join("aa"), machine.home.join("zz"));
    fs::write(machine.home.join("registry.json"), projects).expect("registry");
    machine.write("aa", "config.yml", "ids:\n  key: AA\n");
    let held = |machine: &Machine| machine.rows("SELECT id || ' ' || status || ' ' || scope FROM items ORDER BY id");

    let stray = machine.write("aa", "tickets/ZZ-T1-copy.md", &ticket("ZZ-T1", "doing"));
    machine.fill(Wanted::default()).expect("built");
    assert_eq!(held(&machine), ["ZZ-T1 doing AA"], "nobody else has it");
    let own = machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    machine.fill(Wanted::default()).expect("read");
    assert_eq!(held(&machine), ["ZZ-T1 todo ZZ"], "the store whose key the id carries owns it");

    machine.write("aa", "tickets/ZZ-T1-copy.md", &ticket("ZZ-T1", "superseded"));
    machine.fill_files(&[&stray]);
    assert_eq!(held(&machine), ["ZZ-T1 todo ZZ"], "not replaced");
    remove(&stray);
    machine.fill_files(&[&stray]);
    assert_eq!(held(&machine), ["ZZ-T1 todo ZZ"], "not dropped");

    machine.write("aa", "tickets/ZZ-T1-copy.md", &ticket("ZZ-T1", "review"));
    machine.fill(Wanted::default()).expect("read");
    remove(&own);
    machine.fill_files(&[&own]);
    machine.fill(Wanted::default()).expect("compared");
    assert_eq!(held(&machine), ["ZZ-T1 review AA"], "the copy is seen once the owner has dropped the id");
}

#[test]
fn an_unreadable_file_fails_the_fill_though_the_others_are_in() {
    let machine = Machine::new("unreadable");
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    let blocked = machine.home.join("zz/.ai/tickets/ZZ-T2-b.md");
    fs::create_dir(&blocked).expect("a folder in the place of a file");
    let why = machine.fill(Wanted::default()).expect_err("the failure is told");
    assert!(matches!(&why, Failure::Unread(files) if files.len() == 1), "{why}");
    assert_eq!(machine.statuses(), ["ZZ-T1 todo tickets/ZZ-T1-a.md"]);
    assert!(fs::read_to_string(machine.db().with_file_name(FAILED_MARK)).expect("the mark").contains("ZZ-T2-b.md"));
    fs::remove_dir(&blocked).expect("the folder");
    machine.write("zz", "tickets/ZZ-T2-b.md", &ticket("ZZ-T2", "todo"));
    assert_eq!(machine.fill(Wanted::default()).expect("still due"), (1, 0));
}

#[test]
fn a_file_becomes_its_links_events_and_text() {
    let machine = Machine::new("rows");
    let text = "---\r\nid: ZZ-T1\r\ntitle: \"A # title\"\r\nstatus: todo # a note\r\ncreated: 2026-01-02 03:04\r\nlinks: [ZZ-D1, ZZ-D2]\r\nsupersedes:   # the older one\r\namends: ZZ-D1#1 ZZ-D3\r\n---\r\n\r\nSee [[ZZ-D2]] and [[ZZ-T9]].\r\n- [2026-02-03 04:05] (status) todo -> doing\r\n* [2026-02-04] a bare one\r\n";
    machine.write("zz", "tickets/ZZ-T1-a.md", text);
    machine.write("zz", "inbox/2026-01-01-0001-loops.md", "(bug) login loops \u{1F41B}\n");
    machine.write("zz", "notes/ZZ-N7-plan.md", "# a plan\n");
    machine.fill(Wanted::default()).expect("built");
    assert_eq!(machine.rows("SELECT id FROM items WHERE store = 'notes'"), ["ZZ-NOTES-ZZ-N7-plan"], "as the JavaScript fill names it");
    assert_eq!(machine.rows("SELECT rel || ' ' || to_id FROM links ORDER BY rowid"), ["link ZZ-D1", "link ZZ-D2", "link ZZ-T9", "amends ZZ-D1#1 ZZ-D3"]);
    let events = machine.rows("SELECT ts || ' ' || event || ' ' || detail FROM history WHERE item_id = 'ZZ-T1' ORDER BY rowid");
    assert_eq!(events, ["2026-01-02T03:04 created A # title", "2026-02-03T04:05 status todo -> doing", "2026-02-04 note a bare one"]);
    let capture = "SELECT id || '|' || type || '|' || body_len || '|' || COALESCE(num, 'none') FROM items WHERE store = 'inbox'";
    assert_eq!(machine.rows(capture), ["ZZ-INBOX-2026-01-01-0001-loops|bug|20|none"]);
    let front = machine.rows("SELECT fields FROM item_front WHERE relpath LIKE 'tickets/%'");
    let wanted = r#"{"id":"ZZ-T1","status":"todo","created":"2026-01-02 03:04","links":"[ZZ-D1, ZZ-D2]","supersedes":"","amends":"ZZ-D1#1 ZZ-D3"}"#;
    assert_eq!(front, [wanted]);
}

#[test]
fn a_damaged_or_outdated_database_is_built_anew() {
    let machine = Machine::new("damage");
    let one = machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    machine.fill(Wanted::default()).expect("built");
    let before = machine.statuses();
    let db = Connection::open(machine.db()).expect("open");
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").expect("written back");
    let number = |sql: &str| db.query_row(sql, [], |row| row.get::<_, u32>(0)).expect("a number");
    let (page, root) = (number("PRAGMA page_size"), number("SELECT rootpage FROM sqlite_master WHERE name = 'items'"));
    drop(db);
    let mut raw = fs::OpenOptions::new().write(true).open(machine.db()).expect("raw");
    raw.seek(SeekFrom::Start(u64::from(page) * u64::from(root - 1))).expect("the page");
    raw.write_all(&vec![0xff; page as usize]).expect("damage");
    drop(raw);
    machine.write("zz", "tickets/ZZ-T1-a.md", &(ticket("ZZ-T1", "todo") + "\nmore\n"));
    machine.fill_files(&[&one]);
    assert_eq!(machine.statuses(), before);

    Connection::open(machine.db()).expect("open").execute("UPDATE meta SET value = '5' WHERE key = 'schema_version'", []).expect("older");
    assert_eq!(machine.fill(Wanted::default()).expect("rebuilt"), (1, 0));
    assert_eq!(machine.statuses(), before);
}

#[test]
fn a_held_lock_fails_a_write_and_nothing_else() {
    let machine = Machine::new("locked");
    let one = machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    machine.fill(Wanted::default()).expect("built");
    let holder = Connection::open(machine.db()).expect("open");
    holder.execute_batch("BEGIN IMMEDIATE").expect("the lock");
    let at_once = Wanted { lock_wait_ms: Some(0), ..Wanted::default() };
    assert_eq!(machine.fill(at_once).expect("nothing to write"), (0, 0));
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "done"));
    assert!(matches!(machine.fill(at_once), Err(Failure::Locked)));
    let mark = machine.db().with_file_name(FAILED_MARK);
    assert_eq!(fs::read_to_string(mark).expect("the mark"), "database is locked\n");
    holder.execute_batch("ROLLBACK").expect("released");
    machine.fill_files(&[&one]);
    assert_eq!(machine.statuses(), ["ZZ-T1 done tickets/ZZ-T1-a.md"]);
}

#[test]
fn a_store_nobody_registered_stays_out_of_the_machines_database() {
    let machine = Machine::new("squatter");
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
    machine.write("copy", "config.yml", "ids:\n  key: ZZ\n");
    machine.fill(Wanted::default()).expect("built");
    let root = machine.home.join("copy").to_string_lossy().into_owned();
    assert!(!is_registered(&machine.env, &machine.kit(), &root));
    let one = Wanted { root: Some(&root), ..Wanted::default() };
    assert_eq!(hydrate(&machine.env, &machine.kit(), &one).expect("refused"), Filled::Unregistered);
    assert_eq!(machine.statuses().len(), 1);
    let own = machine.home.join("own.db").to_string_lossy().into_owned();
    hydrate(&machine.env, &machine.kit(), &Wanted { db: Some(&own), ..one }).expect("a database of its own");
    assert!(Path::new(&own).exists());
}

#[test]
fn the_snapshot_in_a_published_copy_is_no_store() {
    let mut machine = Machine::new("snapshot");
    machine.env.set("CLAUDE_KIT_RUNTIME", &machine.home.join("runtime").to_string_lossy());
    machine.write("zz", "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "done"));
    for copy in ["runtime/current", "runtime/abcdef1"] {
        machine.write(copy, "config.yml", "ids:\n  key: ZZ\n");
        machine.write(copy, "tickets/ZZ-T1-a.md", &ticket("ZZ-T1", "todo"));
        let kit = machine.home.join(copy).to_string_lossy().into_owned();
        hydrate(&machine.env, &kit, &Wanted::default()).expect("a fill");
        assert!(matches!(hydrate(&machine.env, &kit, &Wanted::default()), Ok(Filled::Level { reparsed: 0, deleted: 0, .. })), "{copy} fills the database each time");
        assert_eq!(machine.statuses(), ["ZZ-T1 done tickets/ZZ-T1-a.md"]);
    }
}

#[test]
fn frontmatter_an_older_kit_left_out_is_read_in() {
    let machine = Machine::new("fronts");
    machine.write("zz", "decisions/ZZ-D2-a.md", "---\nid: ZZ-D2\namends: ZZ-D1#1\n---\n");
    machine.fill(Wanted::default()).expect("built");
    Connection::open(machine.db()).expect("open").execute_batch("DROP TABLE item_front; DELETE FROM links;").expect("as the older kit leaves it");
    assert_eq!(machine.fill(Wanted::default()).expect("level"), (0, 0), "an ordinary fill does not read every file");
    assert_eq!(fill_fronts(&machine.env, &machine.kit()).expect("read in"), 1);
    assert_eq!(machine.rows("SELECT rel || ' ' || to_id FROM links"), ["amends ZZ-D1#1"]);
    assert_eq!(fill_fronts(&machine.env, &machine.kit()).expect("done"), 0);
}
