//! The kit's web page in a published copy. The tree of the commit builds it itself, so nothing uncommitted is in it. The hook
//! service of a copy serves the page when the copy holds one, so it is put there whole or not at all.
//!
//! A page takes minutes to build. One made from the same sources is taken from a copy that has it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use kit_base::guarded_delete::remove_folder_beneath;
use kit_base::Env;
use serde::{Deserialize, Serialize};

use crate::children::{git, shown};
use crate::export::persist;
use crate::places::{copies, exists, join};

const WORKSPACE: &str = "rust/web-page/Cargo.toml";
/// Everything the page is built from.
const SOURCES: [&str; 3] = ["rust/web-page", "ui/src", "ui/public"];
/// Where the hook service of a copy looks for the page.
const FOLDER: &str = "web-page";
const FRESH: &str = ".web-page.new";
/// In a published copy, what its page was built from and the size of each file.
const RECORD: &str = "page-files.json";
/// Without one of these the page shows nothing.
const NEEDED: [&str; 4] = ["index.html", "page.js", "page_bg.wasm", "page.css"];
/// In the build folder of the programs, that of the page: it is built for the browser, in a workspace of its own.
const TARGET: &str = "page";
const OUT: &str = "page-out";

#[derive(Serialize, Deserialize)]
struct Record {
    sources: String,
    files: BTreeMap<String, u64>,
}

/// The page of one commit.
pub struct Page {
    /// The git trees it is built from.
    sources: String,
}

impl Page {
    /// `None` for a commit that has none.
    pub fn of(repo: &str, commit: &str, env: &Env) -> Result<Option<Page>, String> {
        let trees = |paths: &[&str]| git(repo, &[&["ls-tree", "--full-tree", commit, "--"], paths].concat(), env);
        if trees(&[WORKSPACE])?.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(Page { sources: trees(&SOURCES)?.trim().to_string() }))
    }

    /// Whether `tree` holds this page with every file as it was put there.
    pub fn is_in(&self, tree: &str) -> bool {
        let record = fs::read(join(&[tree, RECORD])).ok().and_then(|text| serde_json::from_slice::<Record>(&text).ok());
        record.is_some_and(|record| record.sources == self.sources && files_of(&join(&[tree, FOLDER])).is_ok_and(|files| files == record.files))
    }

    /// Puts the page in `tree`: that of a copy in `runtime` built from the same sources, or else what `build` makes.
    pub fn put(&self, runtime: &str, tree: &str, build: impl FnOnce() -> Result<String, String>) -> Result<(), String> {
        let held = copies(runtime).into_iter().map(|copy| join(&[runtime, &copy.sha])).find(|copy| self.is_in(copy));
        let from = held.map_or_else(build, |copy| Ok(join(&[&copy, FOLDER])))?;
        let cannot = |why: io::Error| format!("the web page cannot be put in {tree}: {why}");
        let files = files_of(&from).map_err(cannot)?;
        let lacks: Vec<&str> = NEEDED.into_iter().filter(|name| files.get(*name).is_none_or(|size| *size == 0)).collect();
        if !lacks.is_empty() {
            return Err(format!("the web page was built without {}", lacks.join(", ")));
        }
        self.place(runtime, &from, tree, files).map_err(cannot)
    }

    /// Copies `files` into a folder beside the page's, which takes its name last.
    fn place(&self, runtime: &str, from: &str, tree: &str, files: BTreeMap<String, u64>) -> io::Result<()> {
        let (fresh, folder) = (join(&[tree, FRESH]), join(&[tree, FOLDER]));
        clear(runtime, &fresh)?;
        for name in files.keys() {
            let to = join(&[&fresh, name]);
            if let Some(folder) = Path::new(&to).parent() {
                fs::create_dir_all(folder)?;
            }
            fs::copy(join(&[from, name]), &to)?;
            fs::OpenOptions::new().write(true).open(&to)?.sync_all()?;
        }
        clear(runtime, &folder)?;
        fs::write(join(&[tree, RECORD]), serde_json::to_string(&Record { sources: self.sources.clone(), files })?)?;
        persist(|| fs::rename(&fresh, &folder))
    }
}

/// Builds the page of `tree` with `target` as the build folder of the programs, and gives the folder it is in. Cargo is started
/// in `cwd`, whose settings are the ones it reads.
pub fn build(runtime: &str, tree: &str, target: &str, cwd: &str, env: &Env) -> Result<String, String> {
    let out = join(&[target, OUT]);
    clear(runtime, &out).map_err(|why| format!("{out} is left from an earlier build and cannot be removed: {why}"))?;
    let manifest = join(&[tree, WORKSPACE]);
    let mut env = env.clone();
    env.set("CARGO_TARGET_DIR", &join(&[target, TARGET]));
    let failed = |why: String| format!("the build of the web page failed ({why}); it needs `rustup target add wasm32-unknown-unknown`");
    match shown("cargo", &["run", "--locked", "--manifest-path", &manifest, "-p", "build-page", "--", &out], cwd, &env) {
        Ok(0) => Ok(out),
        Ok(code) => Err(failed(format!("cargo ended with {code}"))),
        Err(why) => Err(failed(why)),
    }
}

/// Removes a folder in the runtime folder, when it is there.
fn clear(runtime: &str, folder: &str) -> io::Result<()> {
    if !exists(folder) {
        return Ok(());
    }
    persist(|| remove_folder_beneath(Path::new(runtime), Path::new(folder)))
}

/// The files below a folder with their sizes, by the path below it with `/`.
fn files_of(folder: &str) -> io::Result<BTreeMap<String, u64>> {
    fn walk(folder: &str, below: &str, found: &mut BTreeMap<String, u64>) -> io::Result<()> {
        for entry in fs::read_dir(join(&[folder, below]))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let name = if below.is_empty() { name } else { format!("{below}/{name}") };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(folder, &name, found)?;
            } else if kind.is_file() {
                found.insert(name, entry.metadata()?.len());
            }
        }
        Ok(())
    }
    let mut found = BTreeMap::new();
    walk(folder, "", &mut found)?;
    Ok(found)
}
