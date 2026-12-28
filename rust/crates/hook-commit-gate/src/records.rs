//! What a commit says of the work store: ticket ids that agree with their files, directives a test enforces, test
//! evidence on a closing ticket (`evidenceFloor` of scripts/t.mjs, hooks/lib/directive.mjs) and hand-written holds.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::judges::identical_renames::unmoved_hand_writes;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_shell::source_path::is_source_path;
use kit_store::cache::{project_items, Query, Unavailable};
use kit_store::config::uat_default;
use kit_store::frameworks::hand_writes::pending::ShellTree;
use kit_store::tickets::frontmatter::{field, frontmatter_block, list_field};
use kit_store::tickets::id_utils::id_from_filename;
use regex::Regex;
use serde_json::Value;

use crate::repo::{Repo, HEAD};

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static STORE_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)(?:\.ai/)?(?:tickets|decisions|notes|questions)/[^/]+\.md$"));
static DECISION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)\.ai/decisions/[^/]+\.md$"));
static NOT_DECISION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:^|/)(?:README|_TEMPLATE)\.md$"));
static TICKET: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)\.ai/tickets/(?:archive/)?[^/]+\.md$"));
static NOT_TICKET: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|/)(?:_TEMPLATE|INDEX)\.md$"));
static ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[no-test:\s*[^\]]+\]"));
static EVIDENCE: LazyLock<[Regex; 8]> = LazyLock::new(|| {
    [
        r"(?i-u)\b[\w./-]+\.(?:test|spec)\.[a-z]+\b",
        r"(?i-u)\btests?[\\/][\w./-]+",
        r"(?i)\b(?:npm|pnpm|yarn)\s+test\b",
        r"(?i)\bnode\s+--test\b",
        r"(?i)\b(?:pytest|go\s+test|cargo\s+test|jest|vitest|mocha)\b",
        r"(?i)\b\d+\s+(?:pass(?:ed|ing)|tests? pass)",
        r"(?i)\bsuite green\b",
        r"\b[0-9a-f]{7,40}\b",
    ]
    .map(pattern)
});
static PLAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i-u)(?:^|/)(?:ROADMAP|DECISIONS)\.md$"));
static PLAN_STORE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.ai/(?:tickets|decisions|questions|notes|inbox)/"));
static CITES: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b{ID_CITE_SRC}\b|\[no-log")));

/// The change set touches the plan-of-record.
pub fn touches_plan(changed: &[String]) -> bool {
    changed.iter().any(|f| PLAN.is_match(f) || PLAN_STORE.is_match(f))
}

/// The message cites a work item or says why there is none.
pub fn cites(cited: &str) -> bool {
    CITES.is_match(cited)
}

/// The tree a session's left shell snapshots are read against. This service keeps a call's listing in memory and leaves
/// none, so a snapshot that is found cannot be compared and finds only what its call could have written.
pub struct Tree<'a> {
    pub env: &'a Env,
    pub repo: &'a Repo<'a>,
    /// The index's blobs by path, listed once when first asked.
    index: OnceCell<Result<Index, String>>,
    /// The blobs of HEAD by path, listed once when first asked: a git for each path takes longer than a commit may wait.
    head: OnceCell<Result<HashMap<String, String>, String>>,
}

type Index = HashMap<String, Vec<String>>;

impl<'a> Tree<'a> {
    pub fn new(env: &'a Env, repo: &'a Repo<'a>) -> Tree<'a> {
        Tree { env, repo, index: OnceCell::new(), head: OnceCell::new() }
    }

    fn head_list(&self) -> Result<HashMap<String, String>, String> {
        // `<mode> <type> <blob>\t<path>`
        let entries = self.entries(&["ls-tree", "-r", "-z", HEAD])?;
        entries
            .iter()
            .map(|entry| {
                let parsed = entry.split_once('\t').and_then(|(info, path)| Some((path.to_string(), info.split_whitespace().nth(2)?.to_string())));
                parsed.ok_or_else(|| format!("a tree line not read: {entry}"))
            })
            .collect()
    }

    /// What git lists, one entry per NUL.
    fn entries(&self, args: &[&str]) -> Result<Vec<String>, String> {
        let answer = self.repo.ask(args);
        if !answer.ok {
            return Err(answer.out);
        }
        Ok(answer.out.split('\0').filter(|entry| !entry.trim().is_empty()).map(str::to_string).collect())
    }

    fn list(&self) -> Result<Index, String> {
        let mut index = Index::new();
        // `<mode> <blob> <stage>\t<path>`
        for entry in self.entries(&["ls-files", "-s", "-z"])? {
            let parsed = entry.split_once('\t').and_then(|(info, path)| Some((info.split_whitespace().nth(1)?, path)));
            let (blob, path) = parsed.ok_or_else(|| format!("an index line not read: {entry}"))?;
            index.entry(path.to_string()).or_default().push(blob.to_string());
        }
        Ok(index)
    }
}

impl ShellTree for Tree<'_> {
    type Now = ();

    fn content_hash(&self, root: &str, rel: &str) -> String {
        content_hash_of(root, rel)
    }

    fn is_source(&self, path: &str) -> bool {
        is_source_path(path, self.env)
    }

    fn now(&self, _root: &str) -> Option<()> {
        None
    }

    fn hand_written(&self, _root: &str, _state: &Value, _now: Option<&()>) -> Result<Vec<String>, String> {
        Err("no tree to compare".to_string())
    }

    fn staged(&self, _root: &str, rel: &str) -> Result<Option<String>, String> {
        let index = self.index.get_or_init(|| self.list()).as_ref().map_err(Clone::clone)?;
        match index.get(rel).map(Vec::as_slice) {
            None => Ok(None),
            Some([blob]) => Ok(Some(blob.clone())),
            Some(_) => Err(format!("{rel} is unmerged")),
        }
    }

    fn committed(&self, _root: &str, rel: &str) -> Result<Option<String>, String> {
        if self.repo.head().is_empty() {
            return Ok(None);
        }
        let head = self.head.get_or_init(|| self.head_list()).as_ref().map_err(Clone::clone)?;
        Ok(head.get(rel).cloned())
    }

    fn changed_paths(&self, _root: &str) -> Result<Vec<String>, String> {
        let mut paths = self.entries(&["ls-files", "-z", "-m", "-o", "--exclude-standard"])?;
        paths.extend(self.entries(&["diff", "--cached", "--name-only", "-z"])?);
        // `<tag> <path>`; a lower case tag is assume-unchanged, `S` skip-worktree: git lists no change of either.
        let tagged = self.entries(&["ls-files", "-v", "-z"])?;
        paths.extend(tagged.iter().filter_map(|entry| {
            let (tag, path) = entry.split_once(' ')?;
            (tag == "S" || tag.chars().all(char::is_lowercase)).then(|| path.to_string())
        }));
        paths.sort_unstable();
        paths.dedup();
        Ok(paths)
    }

    fn unmoved(&self, root: &str, paths: Vec<String>) -> Vec<String> {
        unmoved_hand_writes(root, &paths, self.env)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use hook_core::testing::TempDir;
    use kit_base::exec::git_try;
    use kit_store::frameworks::hand_writes::pending::blob_id;

    use super::*;

    #[test]
    fn head_is_listed_once_however_many_paths_are_asked() {
        let temp = TempDir::new("head-blobs");
        let root = temp.path("");
        let env = Env::from_process();
        let names = ["a b.rs", "sub/[x].rs", "sub/c.rs"];
        for name in names {
            temp.write(name, name);
        }
        for args in [&["init", "-q"][..], &["-c", "core.autocrlf=false", "add", "."], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one"]] {
            assert!(git_try(args, &root, &env).ok, "{args:?}");
        }
        let repo = Repo::new(&root, &env, Instant::now() + Duration::from_secs(60));
        let tree = Tree::new(&env, &repo);
        let before = env.starts();
        for name in names {
            assert_eq!(tree.committed(&root, name), Ok(Some(blob_id(name.as_bytes()))), "{name}");
        }
        assert_eq!(tree.committed(&root, "none.rs"), Ok(None));
        assert_eq!(env.starts() - before, 1);
    }

    #[test]
    fn the_staged_blob_is_the_index_entry_whatever_git_is_told_of_it_and_a_damaged_index_is_an_error() {
        let temp = TempDir::new("staged-blob");
        let file = temp.write("a.rs", "shell\n");
        let root = temp.path("");
        let env = Env::from_process();
        for args in [&["init", "-q"][..], &["add", "a.rs"]] {
            assert!(git_try(args, &root, &env).ok, "{args:?}");
        }
        std::fs::write(file, "judged\n").expect("a restored file");
        let repo = Repo::new(&root, &env, Instant::now() + Duration::from_secs(60));
        let staged = || Tree::new(&env, &repo).staged(&root, "a.rs");
        for flag in ["--no-assume-unchanged", "--assume-unchanged", "--skip-worktree"] {
            assert!(git_try(&["update-index", flag, "a.rs"], &root, &env).ok, "{flag}");
            assert_eq!(staged(), Ok(Some(blob_id(b"shell\n"))), "{flag}");
        }
        assert_eq!(Tree::new(&env, &repo).committed(&root, "a.rs"), Ok(None));
        temp.write(".git/index", "damaged");
        assert!(staged().is_err() && Tree::new(&env, &repo).changed_paths(&root).is_err());
    }
}

/// Changed store files whose id another file holds, or whose filename says another id. No store folder is listed: the
/// database names one file per id, so a clash with an unchanged file is seen only while that row names the other one.
/// The second value says why the database could not be asked for duplicates.
pub fn id_integrity(repo: &Repo, changed: &[String]) -> (Option<String>, Option<Unavailable>) {
    let files: Vec<(&String, String, String)> = changed
        .iter()
        .filter(|f| STORE_FILE.is_match(f) && repo.exists(f))
        .filter_map(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            let id = field(frontmatter_block(&repo.read(f)), "id");
            (!id.is_empty()).then(|| (f, id, id_from_filename(name).to_string()))
        })
        .collect();
    if files.is_empty() {
        return (None, None);
    }
    let ids: Vec<&str> = files.iter().map(|(_, id, _)| id.as_str()).collect();
    let (items, unavailable) = match project_items(repo.env, repo.root, Query { ids: &ids, ..Query::default() }) {
        Ok(items) => (items, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let mut duplicates: Vec<String> = Vec::new();
    for id in &ids {
        let mut held: Vec<&str> = items.iter().filter(|(item, _)| item.id == *id).map(|(item, _)| item.file.as_str()).collect();
        for (file, _, _) in files.iter().filter(|(_, other, _)| other == id) {
            let file = file.strip_prefix(".ai/").unwrap_or(file);
            if !held.contains(&file) {
                held.push(file);
            }
        }
        // A row whose file is gone is a move the database has not read yet.
        held.retain(|known| repo.exists(known) || repo.exists(&jspath::join(Style::Posix, &[".ai", known])));
        held.sort_unstable();
        let line = format!("  DUPLICATE {id}: {}", held.join("  ·  "));
        if held.len() > 1 && !duplicates.contains(&line) {
            duplicates.push(line);
        }
    }
    let mismatches: Vec<String> = files
        .iter()
        .filter(|(_, id, named)| !named.is_empty() && id != named)
        .map(|(file, id, named)| format!("  MISMATCH {}: id '{id}' != filename '{named}'", file.strip_prefix(".ai/").unwrap_or(file)))
        .collect();
    if duplicates.is_empty() && mismatches.is_empty() {
        return (None, unavailable);
    }
    let mut lines = vec![String::new(), "BLOCKED: .ai id integrity check failed.".to_string(), String::new()];
    lines.extend(duplicates.iter().cloned());
    lines.extend(mismatches.iter().cloned());
    lines.push(String::new());
    if !duplicates.is_empty() {
        lines.push("  DUPLICATE -> re-key one of the files: node <kit>/scripts/next-id.mjs <store>".to_string());
    }
    if !mismatches.is_empty() {
        lines.push("  MISMATCH  -> make the id and the filename agree: rename the file to <id>-<slug>.md, or set frontmatter `id:` to the filename's id. Canon is <KEY>-D###-slug.md (KIT-D011).".to_string());
    }
    lines.extend(["", "Fix the flagged file(s) then commit.", ""].map(str::to_string));
    (Some(lines.join("\n")), unavailable)
}

fn unenforced(repo: &Repo, text: &str) -> Option<String> {
    let frontmatter = frontmatter_block(text);
    let directive = field(frontmatter, "directive");
    if !directive.eq_ignore_ascii_case("true") && !directive.eq_ignore_ascii_case("yes") {
        return None;
    }
    let paths = list_field(frontmatter, "enforced_by");
    if paths.is_empty() {
        return Some("a directive decision needs `enforced_by: <test paths>` naming the tests that keep it true".to_string());
    }
    let missing: Vec<&str> = paths.iter().map(String::as_str).filter(|p| !repo.exists(p)).collect();
    (!missing.is_empty()).then(|| format!("enforced_by names tests that do not exist: {}", missing.join(", ")))
}

pub fn directives(repo: &Repo, changed: &[String], excluded: &dyn Fn(&str) -> bool, footer: &dyn Fn() -> String) -> Option<String> {
    let offenders: Vec<String> = changed
        .iter()
        .filter(|f| DECISION.is_match(f) && !NOT_DECISION.is_match(f) && !excluded(f) && repo.exists(f))
        .filter_map(|f| unenforced(repo, &repo.read(f)).map(|why| format!("  {f}: {why}")))
        .collect();
    if offenders.is_empty() {
        return None;
    }
    let mut lines = vec![String::new(), "BLOCKED: a directive decision is not enforced by a test (KIT-T554).".to_string(), String::new()];
    lines.extend(offenders);
    lines.extend(
        [
            "",
            "A rule the maintainer states stays true only while a test fails when it is broken.",
            "Add `enforced_by:` (a list of existing test paths) to the decision, or drop `directive: true`.",
            "",
        ]
        .map(str::to_string),
    );
    Some(lines.join("\n") + &footer())
}

/// A ticket newly at its closing status names a test, a suite run or a commit, or says why it has none.
pub fn evidence_floor(repo: &Repo, changed: &[String]) -> Option<String> {
    let tickets: Vec<&String> = changed.iter().filter(|f| TICKET.is_match(f) && !NOT_TICKET.is_match(f) && repo.exists(f)).collect();
    if tickets.is_empty() {
        return None;
    }
    let project_uat = uat_default(repo.root);
    let mut offenders = Vec::new();
    for file in tickets {
        let text = repo.read(file);
        let frontmatter = frontmatter_block(&text);
        let own = field(frontmatter, "uat");
        let closing = if (if own.is_empty() { &project_uat } else { &own }) == "required" { "review" } else { "done" };
        if field(frontmatter, "status") != closing || EVIDENCE.iter().any(|re| re.is_match(&text)) || ESCAPE.is_match(&text) {
            continue;
        }
        let head = repo.text_in(HEAD, file);
        if !head.is_empty() && field(frontmatter_block(&head), "status") == closing {
            continue;
        }
        let id = field(frontmatter, "id");
        offenders.push(format!("  {} → {closing}, but its Notes/History cite no test artifact.", if id.is_empty() { file } else { &id }));
    }
    if offenders.is_empty() {
        return None;
    }
    let mut lines = vec![String::new(), "BLOCKED: a ticket reached its closing transition without test evidence (KIT-T061).".to_string(), String::new()];
    lines.extend(offenders);
    lines.extend(
        [
            "",
            "UAT needs a floor: a closing transition must be test-backed, not self-asserted.",
            "Add ONE to the ticket (then re-commit):",
            "  - a test path (e.g. scripts/foo.test.mjs) or suite-run reference (npm test, \"N passed\"),",
            "  - the test/fixing commit sha, or",
            "  - an explicit escape:  [no-test: <reason>]",
            "",
        ]
        .map(str::to_string),
    );
    Some(lines.join("\n"))
}
