//! The reader of the work-item database, on a small database the JavaScript hydrate built.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use kit_base::Env;
use kit_store::cache::{is_indexed, items, refreshing, unchanged, warm, Query, RELEASE_AFTER_MS};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kit-cache-reader-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".ai/tickets")).expect("fixture folders");
    fs::write(dir.join(".ai/config.yml"), "ids:\n  key: ZZ\n").expect("config");
    dir
}

fn ticket(dir: &Path, id: &str, status: &str) {
    let text = format!("---\nid: {id}\ntype: bug\nstatus: {status}\npriority: high\ntitle: {id} title\n---\n");
    fs::write(dir.join(format!(".ai/tickets/{id}-a.md")), text).expect("ticket");
}

fn hydrate(dir: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/hydrate-db.mjs");
    let ran = Command::new("node").arg(script).arg("--root").arg(dir).arg("--db").arg(dir.join("db.sqlite")).output().expect("node");
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}

fn env_of(dir: &Path) -> Env {
    Env::from_pairs([("CLAUDE_KIT_DB", dir.join("db.sqlite").to_string_lossy().as_ref())])
}

fn ids(env: &Env, statuses: &[&str]) -> Vec<String> {
    let query = Query { scope: "ZZ", stores: &["tickets"], statuses, ids: &[] };
    items(env, &query).expect("items").into_iter().map(|i| i.id).collect()
}

#[test]
fn it_answers_queries_from_many_threads() {
    let dir = scratch("query");
    ticket(&dir, "ZZ-T1", "todo");
    ticket(&dir, "ZZ-T2", "review");
    hydrate(&dir);
    let env = env_of(&dir);
    warm(&env).expect("warm");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert_eq!(ids(&env, &["review"]), ["ZZ-T2"]));
        }
    });
    let one = items(&env, &Query { scope: "ZZ", ids: &["ZZ-T1"], ..Query::default() }).expect("by id");
    assert_eq!((one[0].kind.as_str(), one[0].status.as_str(), one[0].file.as_str()), ("bug", "todo", "tickets/ZZ-T1-a.md"));
    let meta = fs::metadata(dir.join(".ai").join(&one[0].file)).expect("stat");
    let nanos = meta.modified().expect("time").duration_since(std::time::UNIX_EPOCH).expect("epoch").as_nanos();
    let ms = (nanos / 1_000_000_000) as f64 * 1e3 + (nanos % 1_000_000_000) as f64 / 1e6;
    assert_eq!(unchanged(&env, "ZZ", &one[0].file, Some((ms, meta.len()))), Ok(true), "a file read is not read again");
    assert_eq!(unchanged(&env, "ZZ", &one[0].file, Some((ms, meta.len() + 1))), Ok(false));
    assert_eq!(unchanged(&env, "ZZ", "tickets/ZZ-T9-a.md", None), Ok(true));
}

#[test]
fn it_says_why_it_cannot_answer() {
    let dir = scratch("absent");
    let env = env_of(&dir);
    let query = Query { scope: "ZZ", ..Query::default() };
    let why = items(&env, &query).expect_err("no database").to_string();
    assert!(why.starts_with("could not check"), "{why}");
    fs::write(dir.join("db.sqlite"), "not a database").expect("junk");
    items(&env, &query).expect_err("unreadable");
    fs::remove_file(dir.join("db.sqlite")).expect("removed");
    ticket(&dir, "ZZ-T1", "todo");
    hydrate(&dir);
    items(&env, &Query { scope: "QQ", ..Query::default() }).expect_err("a project never read is not an empty one");
}

/// Agents that ask without a pause, while the database is deleted and built anew as a new layout does it.
#[test]
fn a_refresh_may_rebuild_the_database_however_busy_the_queries_are() {
    let dir = scratch("release");
    ticket(&dir, "ZZ-T1", "todo");
    hydrate(&dir);
    let env = env_of(&dir);
    let (over, refused) = (AtomicBool::new(false), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while !over.load(Ordering::SeqCst) {
                    if let Err(why) = items(&env, &Query { scope: "ZZ", ..Query::default() }) {
                        assert!(why.0.contains("being refreshed"), "{why}");
                        refused.fetch_add(1, Ordering::SeqCst);
                    }
                }
            });
        }
        std::thread::sleep(Duration::from_millis(200));
        let refresh = refreshing(&env);
        let gone = ["", "-wal", "-shm"].map(|suffix| dir.join(format!("db.sqlite{suffix}"))).iter().all(|file| !file.exists() || fs::remove_file(file).is_ok());
        ticket(&dir, "ZZ-T2", "todo");
        hydrate(&dir);
        drop(refresh);
        over.store(true, Ordering::SeqCst);
        assert!(gone, "some query held the file");
    });
    assert!(refused.into_inner() > 0, "queries came during the refresh");
    assert_eq!(ids(&env, &[]), ["ZZ-T1", "ZZ-T2"]);
}

/// Another process holds the write lock of a database without WAL, so the query there waits for its busy limit.
#[test]
fn a_query_that_waits_holds_up_no_query_of_another_database() {
    let (slow, quick) = (scratch("slow"), scratch("quick"));
    ticket(&quick, "ZZ-T1", "todo");
    hydrate(&quick);
    let locked = rusqlite::Connection::open(slow.join("db.sqlite")).expect("open");
    locked.execute_batch("CREATE TABLE source_files (scope TEXT); BEGIN EXCLUSIVE;").expect("the lock");
    let (slow, quick) = (env_of(&slow), env_of(&quick));
    warm(&quick).expect("warm");
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| is_indexed(&slow, "ZZ"));
        let mut answered = 0;
        while !waiting.is_finished() {
            assert_eq!(is_indexed(&quick, "ZZ"), Ok(true));
            answered += 1;
        }
        assert!(waiting.join().expect("it ends").is_err());
        assert!(answered > 20, "{answered} answers while the other waited");
    });
}

#[test]
fn an_idle_connection_lets_the_database_be_rebuilt() {
    let dir = scratch("rebuild");
    ticket(&dir, "ZZ-T1", "todo");
    hydrate(&dir);
    let env = env_of(&dir);
    assert_eq!(ids(&env, &[]), ["ZZ-T1"]);
    std::thread::sleep(Duration::from_millis(RELEASE_AFTER_MS * 2 + 500));
    for suffix in ["", "-wal", "-shm"] {
        let file = dir.join(format!("db.sqlite{suffix}"));
        if file.exists() {
            fs::remove_file(&file).expect("the file is not held");
        }
    }
    ticket(&dir, "ZZ-T2", "todo");
    hydrate(&dir);
    assert_eq!(ids(&env, &[]), ["ZZ-T1", "ZZ-T2"]);
}
