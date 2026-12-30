//! What a write does when a file changes, goes or stops answering between the plan and the write. A folder that bears the
//! file's name stands in for a file that is there and cannot be read. Starts no program.

use std::fs;
use std::path::PathBuf;

use super::super::schema::SCHEMA;
use super::*;

struct Store {
    home: PathBuf,
    db: Connection,
}

impl Store {
    fn new(name: &str) -> Store {
        let home = std::env::temp_dir().join(format!("kit-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("tickets")).expect("a store");
        fs::write(home.join("config.yml"), "ids:\n  key: ZZ\n").expect("config");
        let db = Connection::open_in_memory().expect("a database");
        db.execute_batch(SCHEMA).expect("tables");
        Store { home, db }
    }

    fn write(&self, file: &str, id: &str, status: &str) {
        fs::write(self.home.join("tickets").join(file), format!("---\nid: {id}\nstatus: {status}\n---\n")).expect("write");
    }

    fn make_unreadable(&self, file: &str) {
        let path = self.home.join("tickets").join(file);
        fs::remove_file(&path).expect("removed");
        fs::create_dir(&path).expect("a folder of that name");
    }

    fn plan(&self) -> Vec<Plan> {
        plan_all(&self.db, &[self.home.to_string_lossy().into_owned()]).expect("a plan")
    }

    fn apply(&self, plans: &[Plan]) -> Counts {
        apply(&self.db, plans).expect("written")
    }

    fn items(&self) -> Vec<String> {
        let mut statement = self.db.prepare("SELECT id || ' ' || status FROM items ORDER BY id").expect("a query");
        let rows = statement.query_map([], |row| row.get(0)).expect("rows");
        rows.collect::<Result<_>>().expect("text")
    }

    fn is_due(&self, file: &str) -> bool {
        self.plan().iter().any(|plan| plan.changed.iter().any(|(entry, _)| entry.file == file))
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn a_file_that_cannot_be_read_stays_due_and_the_others_are_written() {
    let store = Store::new("unread");
    store.write("ZZ-T1-a.md", "ZZ-T1", "todo");
    store.write("ZZ-T2-b.md", "ZZ-T2", "todo");
    store.make_unreadable("ZZ-T1-a.md");
    let counts = store.apply(&store.plan());
    assert_eq!((counts.reparsed, counts.unread.len()), (1, 1));
    assert!(counts.unread[0].ends_with("ZZ-T1-a.md"), "{:?}", counts.unread);
    assert_eq!(store.items(), ["ZZ-T2 todo"]);
    assert!(store.is_due("ZZ-T1-a.md") && !store.is_due("ZZ-T2-b.md"));
}

#[test]
fn text_read_before_the_file_changed_is_not_stamped_as_the_new_file() {
    let store = Store::new("stale");
    store.write("ZZ-T1-a.md", "ZZ-T1", "todo");
    let early = store.plan();
    store.make_unreadable("ZZ-T1-a.md");
    assert_eq!(store.apply(&early).unread.len(), 1);
    assert!(store.items().is_empty() && store.is_due("ZZ-T1-a.md"));

    fs::remove_dir(store.home.join("tickets/ZZ-T1-a.md")).expect("the folder");
    store.write("ZZ-T1-a.md", "ZZ-T1", "superseded");
    assert_eq!(store.apply(&early).reparsed, 1);
    assert_eq!(store.items(), ["ZZ-T1 superseded"], "read again");
}

#[test]
fn a_file_gone_since_the_plan_is_no_failure() {
    let store = Store::new("gone");
    store.write("ZZ-T1-a.md", "ZZ-T1", "todo");
    let plans = store.plan();
    fs::remove_file(store.home.join("tickets/ZZ-T1-a.md")).expect("removed");
    assert_eq!(store.apply(&plans), Counts::default());
}

#[test]
fn an_id_that_cannot_be_given_back_yet_is_due() {
    let store = Store::new("give-back");
    store.write("ZZ-T1-a.md", "ZZ-T1", "todo");
    store.write("ZZ-T1-b.md", "ZZ-T1", "doing");
    store.apply(&store.plan());
    fs::remove_file(store.home.join("tickets/ZZ-T1-b.md")).expect("removed");
    let plans = store.plan();
    store.make_unreadable("ZZ-T1-a.md");
    let counts = store.apply(&plans);
    assert_eq!((counts.deleted, counts.unread.len()), (1, 1));
    assert!(store.is_due("ZZ-T1-a.md"));
}
