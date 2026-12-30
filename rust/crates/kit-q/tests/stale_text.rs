//! The index never keeps the text a file no longer has (KIT-T2580).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use kit_base::Env;
use kit_q::index::texts::Texts;
use rusqlite::Connection;

const DAY_MS: &str = "86400000";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Repo {
        let dir = std::env::temp_dir().join(format!("kit-q-stale-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("repo")).unwrap();
        let repo = Repo(dir);
        repo.write("a.rs", "fn first() {}\n");
        repo.git(&["init", "-q"]);
        repo.git(&["add", "."]);
        repo.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"]);
        repo
    }

    fn root(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.root().join(name), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        assert!(Command::new("git").args(args).current_dir(self.root()).status().unwrap().success());
    }

    fn finds(&self, text: &str) -> bool {
        let out = Command::new(env!("CARGO_BIN_EXE_kit-q")).args(["code", text]).current_dir(self.root()).env("CLAUDE_KIT_CODE_INDEX_DIR", self.0.join("index")).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains("a.rs:1")
    }

    fn index(&self) -> Connection {
        let file = fs::read_dir(self.0.join("index")).unwrap().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|ext| ext == "db"));
        Connection::open(file.unwrap()).unwrap()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mtime(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

#[test]
fn a_file_put_back_after_it_was_read_is_read_again() {
    let repo = Repo::new("put-back");
    let file = repo.root().join("a.rs");
    assert!(repo.finds("first"));
    let committed = mtime(&file);
    repo.write("a.rs", "fn second_text() {}\n");
    assert!(repo.finds("second_text"));
    // As if git had been asked before the change: the state says clean, the row holds the other text.
    let state: String = repo.index().query_row("SELECT value FROM meta WHERE key = 'git'", [], |row| row.get(0)).unwrap();
    assert!(state.contains("a.rs"), "{state}");
    repo.write("a.rs", "fn first() {}\n");
    fs::File::options().append(true).open(&file).unwrap().set_modified(committed).unwrap();
    assert!(repo.finds("first") && !repo.finds("second_text"));
}

#[test]
fn a_file_written_while_the_state_was_clean_is_looked_at_by_the_next_run() {
    let repo = Repo::new("clean-state");
    assert!(repo.finds("first"));
    let state: String = repo.index().query_row("SELECT value FROM meta WHERE key = 'git'", [], |row| row.get(0)).unwrap();
    assert!(state.contains("\"dirty\":[\"a.rs\"]"), "a file just read is not on the list of the next run: {state}");
    assert!(repo.finds("first"));
    let state: String = repo.index().query_row("SELECT value FROM meta WHERE key = 'git'", [], |row| row.get(0)).unwrap();
    assert!(state.contains("\"dirty\":[]"), "{state}");
}

#[test]
fn a_text_is_given_only_for_the_file_as_it_is_and_only_of_the_folder_the_index_is_of() {
    let repo = Repo::new("texts");
    let (root, file) = (repo.root().to_string_lossy().into_owned(), repo.root().join("a.rs"));
    let env = Env::from_pairs([("CLAUDE_KIT_CODE_INDEX_DIR", repo.0.join("index").to_string_lossy().as_ref())]);
    assert!(Texts::of(&root, &env).is_none(), "there is no index yet");
    assert!(repo.finds("first"));
    let now = fs::metadata(&file).unwrap();
    let texts = Texts::of(&root, &env).unwrap();
    assert_eq!(texts.get("a.rs", &now).as_deref(), Some("fn first() {}\n"));
    assert_eq!(texts.get("b.rs", &now), None);
    repo.write("a.rs", "fn second_text() {}\n");
    assert!(repo.finds("second_text"));
    let later = fs::metadata(&file).unwrap();
    assert_eq!((texts.get("a.rs", &now).as_deref(), texts.get("a.rs", &later)), (Some("fn first() {}\n"), None), "as the index was when it was opened");
    drop(texts);
    assert_eq!(Texts::of(&root, &env).unwrap().get("a.rs", &later).as_deref(), Some("fn second_text() {}\n"));
    repo.index().execute("UPDATE meta SET value = 'another folder' WHERE key = 'root'", []).unwrap();
    assert!(Texts::of(&root, &env).is_none());
}

#[test]
fn old_text_under_a_clean_state_is_gone_after_a_day() {
    let repo = Repo::new("day");
    assert!(repo.finds("first") && repo.finds("first"));
    let index = repo.index();
    index.execute("UPDATE files SET mtime = 1", []).unwrap();
    index.execute("UPDATE content SET body = 'fn very_old() {}'", []).unwrap();
    assert!(repo.finds("very_old"));
    index.execute(&format!("UPDATE meta SET value = CAST(value AS INTEGER) - {DAY_MS} WHERE key = 'listed'"), []).unwrap();
    assert!(repo.finds("first") && !repo.finds("very_old"));
}
