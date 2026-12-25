//! The repo a commit is judged in: its files, and what git says of it.
//!
//! A read that got no answer looks like one that found nothing, so [`Repo`] keeps the first of them and the gate refuses the
//! commit with it ([`Repo::unread`]).

use std::cell::RefCell;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Instant;

use kit_base::exec::{git_try_within, GitOutcome};
use kit_base::jspath::{self, Style};
use kit_base::repo_fs::head_commit;
use kit_base::Env;

pub const STAGED: [&str; 3] = ["diff", "--cached", "--name-only"];
/// git's name of the commit before this one, and of what is staged.
pub const HEAD: &str = "HEAD";
pub const INDEX: &str = "";

pub struct Repo<'a> {
    pub root: &'a str,
    pub env: &'a Env,
    /// Each git may take what is left until then.
    until: Instant,
    unread: RefCell<Option<String>>,
}

impl<'a> Repo<'a> {
    pub fn new(root: &'a str, env: &'a Env, until: Instant) -> Repo<'a> {
        Repo { root, env, until, unread: RefCell::default() }
    }

    pub fn left_ms(&self) -> u64 {
        u64::try_from(self.until.saturating_duration_since(Instant::now()).as_millis()).unwrap_or(u64::MAX)
    }

    /// Keeps why something the judgement needs could not be read.
    pub fn note_unread(&self, why: String) {
        self.unread.borrow_mut().get_or_insert(why);
    }

    /// Why the first read that failed did.
    pub fn unread(&self) -> Option<String> {
        self.unread.borrow().clone()
    }

    /// Paths come as they are written, not in octal.
    fn ask_in(&self, dir: &str, args: &[&str]) -> GitOutcome {
        git_try_within(&[&["-C", dir, "-c", "core.quotepath=off"], args].concat(), self.root, self.env, self.left_ms())
    }

    /// What git says in `dir`, "" with the reason noted when it fails.
    pub fn git_in(&self, dir: &str, args: &[&str]) -> String {
        let answer = self.ask_in(dir, args);
        if answer.ok {
            return answer.out;
        }
        self.note_unread(answer.out);
        String::new()
    }

    pub fn git(&self, args: &[&str]) -> String {
        self.git_in(self.root, args)
    }

    /// `HEAD` to compare with, nothing before the first commit.
    pub fn head(&self) -> &'static [&'static str] {
        if head_commit(self.root).is_empty() { &[] } else { &[HEAD] }
    }

    /// The text of a file in [`HEAD`] or the [`INDEX`], "" when it is not there.
    pub fn text_in(&self, rev: &str, rel: &str) -> String {
        if rev == HEAD && self.head().is_empty() {
            return String::new();
        }
        let text = self.ask(&["show", &format!("{rev}:{rel}")]);
        if text.ok {
            return text.out;
        }
        let listing: &[&str] = if rev == HEAD { &["ls-tree", "--name-only", HEAD, "--"] } else { &["--literal-pathspecs", "ls-files", "--"] };
        let listed = self.ask(&[listing, &[rel]].concat());
        if !listed.ok || !listed.out.trim().is_empty() {
            self.note_unread(text.out);
        }
        String::new()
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

    /// What was read of the file or folder `rel`, the default when it is gone, `None` with the reason noted when it is
    /// there and cannot be read.
    pub fn read_or_note<T: Default>(&self, rel: &str, read: std::io::Result<T>) -> Option<T> {
        match read {
            Ok(found) => Some(found),
            Err(error) if error.kind() == ErrorKind::NotFound => Some(T::default()),
            Err(error) => {
                self.note_unread(format!("{} cannot be read: {error}", if rel.is_empty() { "the repo's folder" } else { rel }));
                None
            }
        }
    }

    pub fn ask(&self, args: &[&str]) -> GitOutcome {
        self.ask_in(self.root, args)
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
        "\nBLOCKED: git could not say what this commit holds, so it was not judged.\n\n  {}\n\nRun the commit again. If it is refused again, `git status` shows whether git answers here; mend what is named above first.\n",
        why.trim().replace('\n', "\n  ")
    )
}
