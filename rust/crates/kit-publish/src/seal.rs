//! One published copy: the tree of the commit, its programs, its web page and the links it needs. It is made whole in a folder beside the
//! copies and takes its name last, so no copy is ever half there.

use std::fs;
use std::path::Path;

use kit_base::guarded_delete::remove_folder_beneath;
use kit_base::Env;

use crate::agent_dates;
use crate::export::{export, link, link_modules, persist};
use crate::page::Page;
use crate::places::{exists, join};
use crate::programs::Programs;
use crate::wiring;

const CACHE: &str = "cache";
const CACHE_LINK: &str = ".cache";
pub const UNCHANGED: &str = "not published, `current` is unchanged";

/// Puts the programs of a tree in its `bin/`.
pub type Build<'a> = dyn Fn(&Programs, &str) -> Result<(), String> + 'a;
/// Builds the web page of a tree and gives the folder it is in.
pub type BuildPage<'a> = dyn Fn(&str) -> Result<String, String> + 'a;

pub struct Sealing<'a> {
    pub repo: &'a str,
    pub runtime: &'a str,
    /// The commit in full, so one made meanwhile is not sealed under this one's name.
    pub commit: &'a str,
    /// Its short name, the name of the copy.
    pub sha: &'a str,
    pub env: &'a Env,
    pub build: &'a Build<'a>,
    pub build_page: &'a BuildPage<'a>,
}

fn refuse_unwired(tree: &str) -> Result<(), String> {
    let faults = wiring::faults(tree);
    if faults.is_empty() { Ok(()) } else { Err(format!("{UNCHANGED}.\n  - {}", faults.join("\n  - "))) }
}

impl Sealing<'_> {
    fn copy(&self) -> String {
        join(&[self.runtime, self.sha])
    }

    /// Makes the copy, or gives one that is there the programs and the page it lacks; it is judged anew either way. `notes`
    /// gets what went wrong and stops nothing.
    pub fn seal(&self, notes: &mut Vec<String>) -> Result<(), String> {
        let copy = self.copy();
        let page = Page::of(self.repo, self.commit, self.env)?;
        if !exists(&copy) || !Programs::of(&copy)?.missing(&copy).is_empty() || page.as_ref().is_some_and(|page| !page.is_in(&copy)) {
            let staging = join(&[self.runtime, &format!(".staging-{}-{}", self.sha, std::process::id())]);
            let sealed = self.discard(&staging).and_then(|()| self.fill(&staging, page.as_ref()));
            if let Err(why) = self.discard(&staging) {
                notes.push(why);
            }
            sealed?;
        }
        refuse_unwired(&copy)
    }

    fn discard(&self, staging: &str) -> Result<(), String> {
        if fs::symlink_metadata(staging).is_err() {
            return Ok(());
        }
        persist(|| remove_folder_beneath(Path::new(self.runtime), Path::new(staging))).map_err(|why| format!("{staging} is left behind: {why}"))
    }

    fn fill(&self, staging: &str, page: Option<&Page>) -> Result<(), String> {
        export(self.repo, staging, self.commit, self.env)?;
        agent_dates::write(self.repo, self.commit, staging, self.env)?;
        let programs = Programs::of(staging)?;
        let copy = self.copy();
        let is_there = exists(&copy);
        if !is_there || !programs.missing(&copy).is_empty() {
            (self.build)(&programs, staging)?;
            let missing = programs.missing(staging);
            if !missing.is_empty() {
                return Err(format!("{UNCHANGED}: the build left out {}", missing.join(", ")));
            }
            refuse_unwired(staging)?;
        }
        let whole = if is_there { copy.as_str() } else { staging };
        if let Some(page) = page.filter(|page| !page.is_in(whole)) {
            page.put(self.runtime, whole, || (self.build_page)(staging)).map_err(|why| format!("{UNCHANGED}: {why}"))?;
        }
        if is_there {
            return programs.put(&join(&[staging, "bin"]), &copy, programs.missing(&copy).into_iter());
        }
        let cache = join(&[self.runtime, CACHE]);
        fs::create_dir_all(&cache).map_err(|why| format!("{cache} cannot be made: {why}"))?;
        link(&cache, &join(&[staging, CACHE_LINK]))?;
        link_modules(self.repo, staging)?;
        persist(|| fs::rename(staging, &copy)).map_err(|why| format!("{UNCHANGED}: {copy} cannot be put in place: {why}"))
    }
}
