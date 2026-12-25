//! A commit that moves a submodule pointer names the sha it records (hooks/lib/pin-cite.mjs), and adds back no input
//! binding the framework removed while a standing decision names it (hooks/lib/pin-restore.mjs).

use std::sync::LazyLock;

use hook_file_rules::gitlinks::{staged_pin, tree_pin, worktree_pin};
use kit_base::exec::git;
use kit_base::jspath::{join, Style};
use kit_base::Env;
use kit_store::cache::{project_items, Query};
use regex::Regex;

const SHORT: usize = 8;
const SHOWN: usize = 6;
const BINDING_GREP: &str = "(KeyCode|GamepadButton|MouseButton)::";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static HEX_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b[0-9a-f]{7,40}\b"));
static BINDING: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:KeyCode|GamepadButton|MouseButton)::(\w+)"));
static TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[restore-checked:([^\]]*)\]"));

/// The repo, the commit message and whether the commit takes a path from the work tree.
pub struct Pins<'a> {
    pub root: &'a str,
    pub message: &'a str,
    pub from_worktree: &'a dyn Fn(&str) -> bool,
    pub env: &'a Env,
}

pub struct Unnamed {
    path: String,
    recorded: String,
    previous: String,
}

impl Pins<'_> {
    fn recorded(&self, path: &str) -> String {
        let taken = if (self.from_worktree)(path) { worktree_pin(self.root, path, self.env) } else { String::new() };
        if taken.is_empty() { staged_pin(self.root, path, self.env) } else { taken }
    }

    pub fn unnamed(&self, paths: &[String]) -> Vec<Unnamed> {
        let cited: Vec<String> = HEX_WORD.find_iter(self.message).map(|m| m.as_str().to_lowercase()).collect();
        paths
            .iter()
            .filter_map(|path| {
                let previous = tree_pin(self.root, "HEAD", path, self.env);
                let recorded = self.recorded(path);
                let moved = !recorded.is_empty() && recorded != previous && !cited.iter().any(|w| recorded.starts_with(w.as_str()));
                moved.then(|| Unnamed { path: path.clone(), recorded, previous })
            })
            .collect()
    }

    /// The bindings the commit's files add that the pointer range removes, each with the decisions that name its input.
    pub fn restored(&self, links: &[String], files: &[String]) -> Vec<(String, Vec<(String, String)>)> {
        if links.is_empty() || files.is_empty() {
            return Vec::new();
        }
        let added = self.added(files);
        if added.is_empty() {
            return Vec::new();
        }
        let removed = self.removed(links);
        let restored: Vec<String> = added.into_iter().filter(|binding| removed.contains(binding)).collect();
        if restored.is_empty() {
            return Vec::new();
        }
        let tags: Vec<&str> = TAG.captures_iter(self.message).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
        let decisions = standing_decisions(self.root, self.env);
        restored
            .into_iter()
            .filter_map(|binding| {
                let input = binding.rsplit(':').next().unwrap_or("");
                let named = pattern(&format!(r"\b{}\b", regex::escape(input)));
                let found: Vec<&(String, String, String)> = decisions.iter().filter(|(_, _, text)| named.is_match(text)).collect();
                let open = !found.is_empty() && !found.iter().any(|(id, _, _)| tags.iter().any(|t| t.contains(id.as_str())));
                open.then(|| (binding.clone(), found.iter().map(|(id, title, _)| (id.clone(), title.clone())).collect()))
            })
            .collect()
    }

    fn added(&self, files: &[String]) -> Vec<String> {
        let (worktree, staged): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| (self.from_worktree)(f));
        let mut delta: Vec<(String, i64)> = Vec::new();
        let diffs: [(&[&str], Vec<&String>); 2] = [(&["diff", "-U0", "HEAD", "--"], worktree), (&["diff", "--cached", "-U0", "--"], staged)];
        for (flags, paths) in diffs {
            if paths.is_empty() {
                continue;
            }
            let mut args = flags.to_vec();
            args.extend(paths.iter().map(|p| p.as_str()));
            for line in git(&args, self.root, self.env).split('\n') {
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
            let previous = tree_pin(self.root, "HEAD", path, self.env);
            let recorded = self.recorded(path);
            if previous.is_empty() || recorded.is_empty() || previous == recorded {
                continue;
            }
            let dir = join(Style::native(), &[self.root, path]);
            let diff = git(&["diff", "-U0", "-G", BINDING_GREP, &previous, &recorded], &dir, self.env);
            for line in diff.split('\n').filter(|l| l.starts_with('-') && !l.starts_with("--- ")) {
                removed.extend(BINDING.find_iter(line).map(|m| m.as_str().to_string()));
            }
        }
        removed
    }
}

/// `(id, title, text)` of each decision in force, listed by the database; only those files are read.
fn standing_decisions(root: &str, env: &Env) -> Vec<(String, String, String)> {
    let query = Query { stores: &["decisions"], ..Query::default() };
    let Ok(found) = project_items(env, root, query) else { return Vec::new() };
    found
        .into_iter()
        .filter(|(item, _)| item.status != "superseded")
        .filter_map(|(item, path)| Some((item.id, item.title, std::fs::read_to_string(path).ok()?)))
        .collect()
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
