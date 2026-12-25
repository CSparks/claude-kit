//! The repo a commit is judged in: its files, and what git says of it.

use std::path::Path;

use kit_base::exec::{git, git_try, GitOutcome};
use kit_base::jspath::{self, Style};
use kit_base::Env;

pub const STAGED: [&str; 3] = ["diff", "--cached", "--name-only"];

pub struct Repo<'a> {
    pub root: &'a str,
    /// The kit's own folder, for what is kept between commits.
    pub kit_root: &'a str,
    pub env: &'a Env,
}

impl Repo<'_> {
    pub fn git(&self, args: &[&str]) -> String {
        let mut all = vec!["-C", self.root];
        all.extend_from_slice(args);
        git(&all, self.root, self.env)
    }

    pub fn path(&self, rel: &str) -> String {
        jspath::join(Style::native(), &[self.root, rel])
    }

    pub fn exists(&self, rel: &str) -> bool {
        Path::new(&self.path(rel)).exists()
    }

    /// The file's text, "" when it cannot be read.
    pub fn read(&self, rel: &str) -> String {
        std::fs::read(self.path(rel)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
    }

    pub fn ask(&self, args: &[&str]) -> GitOutcome {
        git_try(&[&["-C", self.root], args].concat(), self.root, self.env)
    }

    /// The lines git answers with, or why it gave none.
    pub fn lines(&self, args: &[&str]) -> Result<Vec<String>, String> {
        let answer = self.ask(args);
        if !answer.ok {
            return Err(answer.out);
        }
        Ok(answer.out.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
    }
}

pub fn unanswered(why: &str) -> String {
    format!(
        "\nBLOCKED: git could not say what this commit holds, so nothing in it was checked.\n\n  {}\n\n`git status` shows whether git answers here; mend what it names, then commit again.\n",
        why.trim().replace('\n', "\n  ")
    )
}
