//! A commit's tree in a folder of its own, and what this checkout has installed linked into it.

use std::fs;
use std::io;
use std::thread;
use std::time::Duration;

use kit_base::published_link;
use kit_base::Env;

use crate::children::{git_bytes, unpack};
use crate::places::{exists, join};

const TRIES: usize = 10;
const PAUSE: Duration = Duration::from_millis(100);
const MODULES: &str = "node_modules";

/// Tries a file call again for a moment: a scanner may hold what was just written.
pub fn persist<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..TRIES {
        match call() {
            Err(why) if why.kind() == io::ErrorKind::PermissionDenied => thread::sleep(PAUSE),
            done => return done,
        }
    }
    call()
}

/// The tree of `reference` in `dest`.
pub fn export(repo: &str, dest: &str, reference: &str, env: &Env) -> Result<(), String> {
    let tar = git_bytes(repo, &["archive", "--format=tar", reference], env)?;
    fs::create_dir_all(dest).map_err(|why| format!("{dest} cannot be made: {why}"))?;
    unpack(dest, &tar, env)
}

/// Links the installed packages of `repo`, its own and those of each folder with a package.json, into its export.
pub fn link_modules(repo: &str, dest: &str) -> Result<(), String> {
    let folders = fs::read_dir(repo).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let names = folders.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| exists(&join(&[repo, name, "package.json"])));
    for sub in std::iter::once(String::new()).chain(names) {
        let (from, into) = (join(&[repo, &sub, MODULES]), join(&[dest, &sub]));
        if exists(&from) && exists(&into) {
            link(&from, &join(&[&into, MODULES]))?;
        }
    }
    Ok(())
}

pub fn link(from: &str, at: &str) -> Result<(), String> {
    published_link::make(at, from).map_err(|why| format!("{at} cannot be linked to {from}: {why}"))
}
