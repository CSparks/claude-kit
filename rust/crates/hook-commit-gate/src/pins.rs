//! A commit that moves a submodule pointer names the sha it records (hooks/lib/pin-cite.mjs), and adds back no input
//! binding the framework removed while a standing decision names it (hooks/lib/pin-restore.mjs).

use std::sync::LazyLock;

use hook_file_rules::gitlinks::{staged_pin_by, tree_pin_by, worktree_pin_by};
use kit_base::Env;
use kit_store::cache::{project_documents, Unavailable};
use regex::Regex;

use crate::repo::Repo;

const SHORT: usize = 8;
const SHOWN: usize = 6;
const BINDING_GREP: &str = "(KeyCode|GamepadButton|MouseButton)::";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static HEX_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b[0-9a-f]{7,40}\b"));
static BINDING: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:KeyCode|GamepadButton|MouseButton)::(\w+)"));
static TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[restore-checked:([^\]]*)\]"));

/// An added binding and the `(id, title)` of each decision that names its input.
pub type Restored = (String, Vec<(String, String)>);

/// The repo, the commit message and whether the commit takes a path from the work tree.
pub struct Pins<'a> {
    pub repo: &'a Repo<'a>,
    pub message: &'a str,
    pub from_worktree: &'a dyn Fn(&str) -> bool,
}

pub struct Unnamed {
    path: String,
    recorded: String,
    previous: String,
}

impl Pins<'_> {
    fn recorded(&self, path: &str) -> String {
        let (root, ask) = (self.repo.root, |dir: &str, args: &[&str]| self.repo.git_in(dir, args));
        let taken = if (self.from_worktree)(path) { worktree_pin_by(root, path, &ask) } else { String::new() };
        if taken.is_empty() { staged_pin_by(root, path, &ask) } else { taken }
    }

    /// The sha the last commit records, "" when there is none.
    fn previous(&self, path: &str) -> String {
        let repo = self.repo;
        repo.head().first().map_or_else(String::new, |head| tree_pin_by(repo.root, head, path, &|dir, args| repo.git_in(dir, args)))
    }

    pub fn unnamed(&self, paths: &[String]) -> Vec<Unnamed> {
        let cited: Vec<String> = HEX_WORD.find_iter(self.message).map(|m| m.as_str().to_lowercase()).collect();
        paths
            .iter()
            .filter_map(|path| {
                let previous = self.previous(path);
                let recorded = self.recorded(path);
                let moved = !recorded.is_empty() && recorded != previous && !cited.iter().any(|w| recorded.starts_with(w.as_str()));
                moved.then(|| Unnamed { path: path.clone(), recorded, previous })
            })
            .collect()
    }

    /// The bindings the commit's files add that the pointer range removes, each with the decisions that name its input.
    pub fn restored(&self, links: &[String], files: &[String]) -> Result<Vec<Restored>, Unavailable> {
        if links.is_empty() || files.is_empty() {
            return Ok(Vec::new());
        }
        let added = self.added(files);
        if added.is_empty() {
            return Ok(Vec::new());
        }
        let removed = self.removed(links);
        let restored: Vec<String> = added.into_iter().filter(|binding| removed.contains(binding)).collect();
        if restored.is_empty() {
            return Ok(Vec::new());
        }
        let tags: Vec<&str> = TAG.captures_iter(self.message).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
        let decisions = standing_decisions(self.repo.root, self.repo.env)?;
        Ok(restored
            .into_iter()
            .filter_map(|binding| {
                let input = binding.rsplit(':').next().unwrap_or("");
                let named = pattern(&format!(r"\b{}\b", regex::escape(input)));
                let found: Vec<&(String, String, String)> = decisions.iter().filter(|(_, _, text)| named.is_match(text)).collect();
                let open = !found.is_empty() && !found.iter().any(|(id, _, _)| tags.iter().any(|t| t.contains(id.as_str())));
                open.then(|| (binding.clone(), found.iter().map(|(id, title, _)| (id.clone(), title.clone())).collect()))
            })
            .collect())
    }

    fn added(&self, files: &[String]) -> Vec<String> {
        let (worktree, staged): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| (self.from_worktree)(f));
        let mut delta: Vec<(String, i64)> = Vec::new();
        let diffs = [([&["diff", "-U0"], self.repo.head()].concat(), worktree), (vec!["diff", "--cached", "-U0"], staged)];
        for (mut args, paths) in diffs {
            if paths.is_empty() {
                continue;
            }
            args.push("--");
            args.extend(paths.iter().map(|p| p.as_str()));
            for line in self.repo.git(&args).split('\n') {
                if line.starts_with("+++ ") || line.starts_with("--- ") || !line.starts_with(['+', '-']) {
                    continue;
                }
                let step = if line.starts_with('+') { 1 } else { -1 };
                for found in BINDING.find_iter(line) {
                    match delta.iter_mut().find(|(b, _)| b == found.as_str()) {
                        Some((_, n)) => *n += step,
                        None => delta.push((found.as_str().to_string(), step)),
                    }
                }
            }
        }
        delta.into_iter().filter(|(_, n)| *n > 0).map(|(binding, _)| binding).collect()
    }

    fn removed(&self, links: &[String]) -> Vec<String> {
        let mut removed = Vec::new();
        for path in links {
            let previous = self.previous(path);
            let recorded = self.recorded(path);
            let is_checked_out = self.repo.exists(&format!("{path}/.git"));
            if !is_checked_out || previous.is_empty() || recorded.is_empty() || previous == recorded {
                continue;
            }
            let diff = self.repo.git_in(&self.repo.path(path), &["diff", "-U0", "-G", BINDING_GREP, &previous, &recorded]);
            for line in diff.split('\n').filter(|l| l.starts_with('-') && !l.starts_with("--- ")) {
                removed.extend(BINDING.find_iter(line).map(|m| m.as_str().to_string()));
            }
        }
        removed
    }
}

/// `(id, title, text)` of each decision in force, all from the database.
fn standing_decisions(root: &str, env: &Env) -> Result<Vec<(String, String, String)>, Unavailable> {
    let found = project_documents(env, root, &["decisions"], &["superseded"])?;
    Ok(found.into_iter().map(|d| (d.id, d.title.clone(), format!("{}\n{}\n{}", d.title, d.summary, d.body))).collect())
}

pub fn unnamed_message(problems: &[Unnamed], footer: &str, whole_tree_add: bool) -> String {
    let short = |sha: &str| sha.get(..SHORT).unwrap_or(sha).to_string();
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: this commit moves {} submodule pointer(s) and its message does not name the sha recorded (KIT-T1363).", problems.len()),
        String::new(),
    ];
    lines.extend(problems.iter().map(|p| {
        let was = if p.previous.is_empty() { String::new() } else { format!(", was {}", short(&p.previous)) };
        format!("  {}: records {} ({}){was}", p.path, short(&p.recorded), p.recorded)
    }));
    lines.extend(
        [
            "",
            "A pin message names the commit the gitlink points at, read from git, never from memory: another writer may have",
            "committed in the submodule since. Put that sha in the message (e.g. \"Pin <path> to <sha>: ...\"), or stage the pointer",
            "you meant first (git -C <path> checkout <sha>, then git add <path>).",
            "",
        ]
        .map(str::to_string),
    );
    if whole_tree_add {
        lines.extend(
            [
                "This call's `git add` was read as the whole tree (-A, `.`, or a variable or form the gate cannot read), so the pointer",
                "was judged from the work tree. If the add names no pointer: write its paths literally, or stage and commit in separate calls.",
                "",
            ]
            .map(str::to_string),
        );
    }
    lines.push(footer.to_string());
    lines.join("\n")
}

pub fn restored_message(problems: &[(String, Vec<(String, String)>)], footer: &str) -> String {
    let mut lines = vec![
        String::new(),
        "BLOCKED: this pin bump adds back an input binding the framework removed, and this game has recorded decisions about that input (KIT-T1979).".to_string(),
        String::new(),
    ];
    for (binding, decisions) in problems {
        lines.push(format!("  {binding}"));
        lines.extend(decisions.iter().take(SHOWN).map(|(id, title)| format!("    q show {id}   {title}")));
        if decisions.len() > SHOWN {
            lines.push(format!("    and {} more", decisions.len() - SHOWN));
        }
    }
    lines.extend(
        [
            "",
            "A removed framework default is not restored in a game to keep an upgrade behaviour-neutral. Read each decision:",
            "  - it rules the binding out, or says nothing for keeping it: take the binding out of this commit;",
            "  - it says the game keeps the binding: add [restore-checked: <that decision id> <its words that allow it>] to the message;",
            "  - unclear: leave it out and name it in your report, so the coordinator asks the maintainer.",
            "",
        ]
        .map(str::to_string),
    );
    lines.push(footer.to_string());
    lines.join("\n")
}
