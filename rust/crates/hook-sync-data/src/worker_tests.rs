//! A sync beside a writer that puts a copy next to a store file and renames it over that file. A test starts at most 40
//! gits, one after the other; each ends by itself.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use hook_core::testing::TempDir;

use super::sync;
use crate::step_tests::{commit, git, machine_env};
use crate::waiting::Step;

thread_local! {
    static HELD: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// A file no other program can read, gone once this is dropped.
pub struct Held(PathBuf, Option<fs::File>);

impl Drop for Held {
    fn drop(&mut self) {
        self.1 = None;
        let _ = fs::remove_file(&self.0);
    }
}

/// For the first `add`, the file that is to vanish under it.
pub fn hold(args: &[&str]) -> Option<Held> {
    let file = HELD.with_borrow_mut(|held| held.take_if(|_| args.first() == Some(&"add")))?;
    #[cfg(windows)]
    let open = std::os::windows::fs::OpenOptionsExt::share_mode(fs::OpenOptions::new().read(true), 0).open(&file).ok();
    #[cfg(not(windows))]
    let open = {
        let _ = fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0));
        None
    };
    Some(Held(file, open))
}

/// A data repo whose one store lies where a project's `.ai` leads, with a change to sync.
fn changed_store(temp: &TempDir) -> (String, String, kit_base::Env) {
    let (data, env) = (temp.path("data"), machine_env(&temp.path("")));
    fs::create_dir_all(&data).expect("folder");
    git(&data, &env, &["init", "-q", "-b", "main"]);
    git(&data, &env, &["config", "core.autocrlf", "false"]);
    commit(&data, &env, &[("projects/.ai/SESSION.md", "one\n"), ("projects/other/x.md", "x\n")], "seed");
    fs::write(format!("{data}/projects/.ai/SESSION.md"), "two\n").expect("a change");
    fs::write(format!("{data}/projects/other/x.md"), "in flight\n").expect("another project's");
    (format!("{data}/projects"), data, env)
}

fn committed(data: &str, env: &kit_base::Env) -> String {
    git(data, env, &["show", "--format=", "--name-only", "HEAD"])
}

#[test]
fn a_writers_copy_is_neither_added_nor_a_reason_to_sync() {
    let temp = TempDir::new("sync-copy");
    let (project, data, env) = changed_store(&temp);
    let copy = format!("{data}/projects/.ai/.SESSION.md.4242.tmp");
    fs::write(&copy, "tw").expect("a copy");
    temp.write("data/projects/.ai/notes/new/kept.tmp", "a file of the store in a new folder\n");
    assert!(sync(&project, &data, &env, &Step::default()).is_ok_and(|said| said.contains("committed")));
    assert_eq!(committed(&data, &env), "projects/.ai/SESSION.md\nprojects/.ai/notes/new/kept.tmp");
    let head = git(&data, &env, &["rev-parse", "HEAD"]);
    assert!(sync(&project, &data, &env, &Step::default()).is_ok_and(|said| said.is_empty()), "nothing but the copy is left");
    assert_eq!(git(&data, &env, &["rev-parse", "HEAD"]), head);
    assert!(fs::exists(copy).expect("a look"), "it is the writer's");
}

#[test]
fn a_file_that_vanishes_under_the_add_does_not_fail_the_sync() {
    let temp = TempDir::new("sync-vanished");
    let (project, data, env) = changed_store(&temp);
    let gone = PathBuf::from(format!("{data}/projects/.ai/note.md.tmp"));
    fs::write(&gone, "soon renamed\n").expect("a file");
    HELD.set(Some(gone.clone()));
    let said = sync(&project, &data, &env, &Step::default());
    assert!(HELD.take().is_none() && !gone.exists(), "it was there for the first add alone");
    assert!(said.as_ref().is_ok_and(|said| said.contains("committed")), "{:?}", said.err().map(|said| said.text));
    assert_eq!(committed(&data, &env), "projects/.ai/SESSION.md");
}
