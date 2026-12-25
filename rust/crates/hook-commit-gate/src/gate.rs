//! The commit's repo and file set, and each rule asked of it in the order hooks/commit-gate.mjs asks them.

use std::path::Path;

use hook_core::{Answer, Call};
use hook_dispatch_rules::commit_cite_keys::foreign_cite_problem;
use hook_file_rules::data_repo::{data_projects_spanned, is_data_repo};
use hook_file_rules::gitlinks::gitlink_paths;
use hook_file_rules::message_file_owner::message_file_problem;
use kit_base::exec::{git, git_try, GitOutcome};
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root};
use kit_base::repo_fs::head_commit;
use kit_base::Env;
use kit_shell::hits::git_calls::commit_call;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_shell::shell_cwd::payload_start_dir;
use kit_shell::shell_segments::shell_of_tool;
use kit_shell::source_path::is_generated_path;
use kit_store::cache::say_once;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::dispatch::live_claims::overlapping_holders;
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::hand_writes::pending::pending_hand_writes;
use kit_store::frameworks::hand_writes::{hold_kinds, hold_remedy};
use kit_store::frameworks::path_overlap::overlaps;
use kit_store::frameworks::turn_writes::{foreign_paths, record_submodule_activity, turn_start_ms, turn_writes};
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::session_overlap::{overlap_lines, OverlapQuery};
use kit_store::tool_writes::writer_id;
use kit_store::turn_state::TurnStore;
use tree_changes::turns_of;

use crate::claims::{claim_submodule_pin, foreign, foreign_message, unclaimed, unclaimed_message, Writer};
use crate::parse::{commit_spec, from_root, message, pathspec_files, same_command_adds, Spec, EVERYTHING, WHOLE_TREE};
use crate::pins::{restored_message, unnamed_message, Pins};
use crate::staged_patch::{self, Staged, ROUTE};
use crate::{coverage, docs, provenance, records, unchecked};

const CODE: &str = "ts tsx js jsx mjs cjs rs py go java rb php cs swift kt c cc cpp cxx h hpp css scss sass less vue svelte sql";
/// Paths listed before a list collapses to "+N more".
const MAX_SHOWN: usize = 10;

/// The repo a commit is judged in.
pub struct Repo<'a> {
    pub root: &'a str,
    pub env: &'a Env,
}

impl Repo<'_> {
    pub fn git(&self, args: &[&str]) -> String {
        let mut all = vec!["-C", self.root];
        all.extend_from_slice(args);
        git(&all, self.root, self.env)
    }

    fn path(&self, rel: &str) -> String {
        jspath::join(Style::native(), &[self.root, rel])
    }

    pub fn exists(&self, rel: &str) -> bool {
        Path::new(&self.path(rel)).exists()
    }

    /// The file's text, "" when it cannot be read.
    pub fn read(&self, rel: &str) -> String {
        std::fs::read(self.path(rel)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
    }

    fn ask(&self, args: &[&str]) -> GitOutcome {
        git_try(&[&["-C", self.root], args].concat(), self.root, self.env)
    }

    /// The lines git answers with, or why it gave none.
    fn lines(&self, args: &[&str]) -> Result<Vec<String>, String> {
        let answer = self.ask(args);
        if !answer.ok {
            return Err(answer.out);
        }
        Ok(answer.out.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
    }
}

const STAGED: [&str; 3] = ["diff", "--cached", "--name-only"];

fn unanswered(why: &str) -> String {
    format!(
        "\nBLOCKED: git could not say what this commit holds, so nothing in it was checked.\n\n  {}\n\n`git status` shows whether git answers here; mend what it names, then commit again.\n",
        why.trim().replace('\n', "\n  ")
    )
}

fn unique(lists: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    lists.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

fn more(count: usize) -> Option<String> {
    (count > MAX_SHOWN).then(|| format!("  +{} more", count - MAX_SHOWN))
}

const TREE_ADD_WARNING: &str = "\n⚠ tree-wide `git add` in the shared workflow-data repo (claude-kit-data).\n\n  -A / . stage the WHOLE repo regardless of cwd, so this sweeps every other\n  project's subtree — including a live session's half-written edits — into your commit.\n\n  Add by explicit pathspec instead:\n    git -C <data-repo> add -- projects/<name>\n";

struct Commit<'a> {
    call: &'a Call,
    repo: Repo<'a>,
    turns: TurnStore,
    writer: Writer<'a>,
    command: &'a str,
    shell: &'static str,
    dir: String,
    spec: Spec,
    adds: Vec<String>,
    changed: Vec<String>,
    cited: String,
    message_file: String,
    unreadable: String,
    notes: String,
    faults: Vec<(&'static str, String)>,
}

impl Commit<'_> {
    fn footer(&self, check: &str) -> String {
        exclude_footer(check, &self.call.transcript())
    }

    fn excluded(&self, check: &str, file: &str) -> bool {
        path_excluded(self.repo.root, check, file)
    }

    fn from_worktree(&self, file: &str) -> bool {
        self.spec != Spec::Staged || self.adds.iter().any(|a| a == ".") || overlaps(&self.adds, &[file])
    }

    fn message_arg(&self) -> String {
        if self.message_file.is_empty() { "-m \"<message>\"".to_string() } else { format!("-F \"{}\"", self.message_file) }
    }

    /// The files the commit takes, or what git said when it could not list them.
    fn change_set(&self) -> Result<Vec<String>, String> {
        let repo = &self.repo;
        let ask = |args: &[&str]| repo.ask(args);
        if let Spec::Paths(paths) = &self.spec {
            let paths: Vec<String> = paths.iter().map(|path| from_root(repo.root, &self.dir, path, repo.env)).collect();
            return pathspec_files(&paths, &ask);
        }
        let mut lists = Vec::new();
        if matches!(self.spec, Spec::All | Spec::Tree) {
            // Before the first commit there is no HEAD to compare with.
            let head: &[&str] = if head_commit(repo.root).is_empty() { &[] } else { &["HEAD"] };
            lists.push(repo.lines(&[&["diff", "--name-only"], head].concat())?);
        }
        lists.push(repo.lines(&STAGED)?);
        if self.spec == Spec::Tree {
            lists.push(repo.lines(&["ls-files", "--others", "--exclude-standard"])?);
        } else if !self.adds.is_empty() {
            lists.push(pathspec_files(&self.adds, &ask)?);
        }
        Ok(unique(lists.into_iter().flatten()))
    }

    fn pins(&mut self) -> Option<String> {
        let links = gitlink_paths(self.repo.root, self.repo.env);
        let from_worktree = |f: &str| self.from_worktree(f);
        let pins = Pins { root: self.repo.root, message: &self.cited, from_worktree: &from_worktree, env: self.repo.env };
        let pick = |check: &str, linked: bool| -> Vec<String> {
            self.changed.iter().filter(|f| links.contains(*f) == linked && !self.excluded(check, f)).cloned().collect()
        };
        let unnamed = pins.unnamed(&pick("pin-sha", true));
        if !unnamed.is_empty() {
            return Some(unnamed_message(&unnamed, &self.footer("pin-sha"), self.adds.iter().any(|a| a == ".")));
        }
        let moving = pick("pin-restore", true);
        let absorbed = if moving.is_empty() { Vec::new() } else { pick("pin-restore", false) };
        match pins.restored(&moving, &absorbed) {
            Ok(restored) => (!restored.is_empty()).then(|| restored_message(&restored, &self.footer("pin-restore"))),
            Err(why) => {
                let said = say_once(self.repo.env, self.writer.session, &why).unwrap_or_default();
                self.notes.push_str(&said);
                None
            }
        }
    }

    fn hand_writes(&mut self) -> Option<String> {
        let (root, session) = (self.repo.root, self.call.payload.session_id());
        let tree = records::Tree { env: self.repo.env };
        let mut held = pending_hand_writes(&self.turns, root, session, &self.changed, &tree, self.call.clock.now_ms);
        held.retain(|f| !self.excluded("source-shell-write", f));
        if held.is_empty() {
            return None;
        }
        let kinds = hold_kinds(&self.turns, root, session, &held);
        let all_shell = kinds.iter().all(|(_, kind)| *kind == "shell");
        let why = if all_shell { "were written by a shell call, not Edit or Write" } else { "are held: changed outside Edit and Write" };
        let mut lines = vec![String::new(), format!("BLOCKED: {} path(s) in this commit {why} (KIT-T706).", held.len()), String::new()];
        lines.extend(kinds.iter().take(MAX_SHOWN).map(|(path, kind)| {
            let note = match *kind {
                "codex" => "  (a Codex patch record accounts for this change)",
                "unjudged" => "  (changed since a shell call the hand-write check could not finish)",
                _ => "",
            };
            format!("  {path}{note}")
        }));
        lines.extend(more(held.len()));
        lines.push(String::new());
        lines.push("Edit and Write run the pre-write checks (file length, comment prose, literals) that a shell write skips.".to_string());
        lines.extend(hold_remedy(kinds.iter().any(|(_, kind)| *kind == "codex")).into_iter().map(str::to_string));
        lines.push(String::new());
        Some(lines.join("\n") + &self.footer("source-shell-write"))
    }

    fn unchecked(&mut self) -> Option<String> {
        let held = unchecked::held(self.call, &self.turns, self.repo.root, &self.changed, &|f| self.from_worktree(f));
        for warning in held.warnings {
            self.notes.push_str(&warning);
            self.notes.push('\n');
        }
        (!held.refusal.is_empty()).then_some(held.refusal)
    }

    /// Source another session wrote: in the kit's checkout by live claim, elsewhere by this session's write ledger.
    fn foreign_session(&mut self) -> Option<String> {
        let (root, session) = (self.repo.root, self.call.payload.session_id());
        let judged = if self.spec == Spec::Tree {
            match self.repo.lines(&STAGED) {
                Ok(staged) => staged,
                Err(why) => return Some(unanswered(&why)),
            }
        } else {
            self.changed.clone()
        };
        let kit = is_kit_checkout(Path::new(root));
        let now = self.call.clock.now_ms;
        let holders = if kit {
            // Which session's kit script wrote a file is not known here (kit-script-writes.mjs has no port): the claim stands.
            let authored_by_other = |_: &str, _: &str, _: &str| false;
            let query = OverlapQuery {
                holders: &self.writer.holders,
                turns: &self.turns,
                tree: root,
                session,
                paths: &judged,
                now_ms: now,
                env: self.repo.env,
                authored_by_other: &authored_by_other,
            };
            match overlapping_holders(&query, self.writer.agent, &content_hash_of) {
                Ok(found) => found,
                Err(error) => {
                    self.faults.push(("foreign-path", error.to_string()));
                    return None;
                }
            }
        } else {
            Vec::new()
        };
        let mut paths: Vec<String> = if kit {
            holders.iter().flat_map(|h| h.files.iter().cloned()).collect()
        } else {
            foreign_paths(&self.turns, root, &judged, session, self.repo.env)
        };
        paths.retain(|f| !self.excluded("commit-foreign", f) && !is_generated_path(f, self.repo.env));
        if paths.is_empty() {
            return None;
        }
        let why = if kit { "have uncommitted changes from another live session (KIT-D155)" } else { "were not written by this session (KIT-T407)" };
        let mut lines = vec![String::new(), format!("BLOCKED: {} path(s) in this commit {why}.", paths.len()), String::new()];
        if kit {
            lines.extend(overlap_lines(&holders, now));
        } else {
            lines.extend(paths.iter().take(MAX_SHOWN).map(|f| format!("  {f}")));
            lines.extend(more(paths.len()));
        }
        lines.extend(
            [
                "",
                "Another session's work is in this tree; a directory-wide add would publish it under your message.",
                "Stage and commit only your own files by explicit path:",
                "  git add -- <your files>   &&   git commit -m \"<msg>\" -- <your files>",
                "Foreign paths intended (e.g. a resumed session finishing earlier work): add [commit-foreign: <reason>] to the message.",
            ]
            .map(str::to_string),
        );
        lines.extend(ROUTE.map(str::to_string));
        lines.push(String::new());
        Some(lines.join("\n") + &self.footer("commit-foreign"))
    }

    fn other_writers(&mut self) -> Option<String> {
        if self.writer.session.is_empty() {
            return None;
        }
        match foreign(&self.writer, &self.changed) {
            Ok(mut found) => {
                found.retain(|f| !self.excluded("commit-foreign", &f.rel));
                return (!found.is_empty()).then(|| foreign_message(&found, &self.changed, &self.message_arg(), &self.footer("commit-foreign")));
            }
            Err(error) => self.faults.push(("other-writer-claim", error.to_string())),
        }
        None
    }

    fn unclaimed_staged(&mut self) -> Option<String> {
        if self.writer.session.is_empty() || matches!(self.spec, Spec::Paths(_)) {
            return None;
        }
        let mut staged = match self.repo.lines(&STAGED) {
            Ok(staged) => staged,
            Err(why) => return Some(unanswered(&why)),
        };
        staged.retain(|f| !overlaps(&self.adds, &[f]) && !self.excluded("commit-foreign", f) && !is_generated_path(f, self.repo.env));
        match unclaimed(&self.writer, &self.turns, &staged) {
            Ok(found) => (!found.is_empty()).then(|| unclaimed_message(&found, &staged, &self.message_arg(), &self.footer("commit-foreign"))),
            Err(error) => {
                self.faults.push(("unclaimed-staged", error.to_string()));
                None
            }
        }
    }

    /// A bare commit takes the whole index: the staged paths this turn did not write are named.
    fn warn_bare(&mut self) {
        if self.spec != Spec::Staged {
            return;
        }
        let authored = turn_writes(&self.turns, self.repo.root, turn_start_ms(&self.turns, self.repo.root));
        let foreign: Vec<&String> = self.changed.iter().filter(|f| !authored.contains(f)).collect();
        if foreign.is_empty() || authored.is_empty() {
            return;
        }
        let mut lines = vec![String::new(), format!("⚠ bare `git commit` — {} staged path(s) this turn did NOT write:", foreign.len()), String::new()];
        lines.extend(foreign.iter().take(MAX_SHOWN).map(|f| format!("  {f}")));
        lines.extend(more(foreign.len()));
        lines.extend(
            [
                "",
                "They will ride along under this commit message. If that is not intended, commit a pathspec:",
                "  git commit -m \"<msg>\" -- <the files this turn changed>",
                "",
            ]
            .map(str::to_string),
        );
        self.notes.push_str(&lines.join("\n"));
    }

    fn repo_rules(&self) -> Option<String> {
        let staged = self.spec == Spec::Staged;
        let refused = |found: String, check: &str| format!("\nBLOCKED: {found}\n{}", self.footer(check));
        docs::violation(&self.repo, &self.changed, staged, &|f| self.excluded("doc-tree", f))
            .map(|found| refused(found, "doc-tree"))
            .or_else(|| {
                coverage::violation(&self.repo, &self.changed, staged, &self.cited, &|f| self.excluded("crate-test-coverage", f))
                    .map(|found| refused(found, "crate-test-coverage"))
            })
    }

    /// The citation the plan-of-record asks of a code commit.
    fn citation(&self) -> Option<String> {
        let code = self.changed.iter().any(|f| {
            let ext = f.rsplit('.').next().unwrap_or("").to_lowercase();
            CODE.split(' ').any(|c| c == ext) && !self.excluded("commit-log", f)
        });
        if code && !self.cited.contains("[no-log") {
            if let Some(found) = foreign_cite_problem(self.repo.root, &self.changed, &self.cited, self.repo.env) {
                let expected: Vec<String> = found.expected.iter().map(|k| format!("{k}-T###")).collect();
                return Some(
                    [
                        String::new(),
                        format!("BLOCKED: this commit cites {}, a key outside this repo's store (KIT-T799).", found.cited.join(", ")),
                        String::new(),
                        format!("Cite a {} item in the message, or include '[no-log: <reason>]'.", expected.join(" / ")),
                        String::new(),
                    ]
                    .join("\n")
                        + &self.footer("commit-log"),
                );
            }
        }
        if records::touches_plan(&self.changed) || records::cites(&self.cited) || !code {
            return None;
        }
        let centralized = self.repo.exists(".claude-project");
        let mut lines = vec![String::new()];
        lines.push(if centralized {
            "BLOCKED: code commit with no ticket citation (workflow data is centralized — KIT-D008).".to_string()
        } else {
            "BLOCKED: this commit changes code but does not touch the plan-of-record.".to_string()
        });
        lines.push(String::new());
        if !self.unreadable.is_empty() {
            lines.push(format!("The -F file {} could not be read, so its message was not judged: it is missing, or its path is built from a", self.unreadable));
            lines.push("variable the gate cannot resolve. Name the file by a literal path, or cite the ticket in the command text.".to_string());
            lines.push(String::new());
        }
        lines.push("Before committing, do ONE of:".to_string());
        let options: &[&str] = if centralized {
            &["  - cite the ticket in the message (e.g. 'implements HOD-T045' / 'KIT-T007'), or", "  - if genuinely not trackable work, include '[no-log: <reason>]'."]
        } else {
            &[
                "  - update the plan-of-record (ROADMAP / a .ai/ticket) in this commit, or",
                "  - record a decision in DECISIONS, or",
                "  - cite the item in the message (e.g. 'implements HOD-T041' / 'KIT-T007'), or",
                "  - if genuinely not trackable work, include '[no-log: <reason>]'.",
            ]
        };
        lines.extend(options.iter().map(ToString::to_string));
        lines.extend(["", "Unlogged work is lost across sessions. This gate is the enforcement, not memory.", ""].map(str::to_string));
        Some(lines.join("\n") + &self.footer("commit-log"))
    }

    fn refusal(&mut self) -> Option<String> {
        if let Some(found) = self.pins().or_else(|| self.hand_writes()).or_else(|| self.unchecked()) {
            return Some(found);
        }
        let staged = staged_patch::verdict(&Staged {
            root: self.repo.root,
            cited: &self.cited,
            command: self.command,
            shell: self.shell,
            dir: &self.dir,
            bare: self.spec == Spec::Staged,
            env: self.repo.env,
        });
        if let Some(Err(why)) = &staged {
            let head = format!("\nBLOCKED: [staged-patch] refused, {why} (KIT-T1912).\n\n{}\n", ROUTE.join("\n"));
            return Some(head + &self.footer("commit-foreign"));
        }
        let lifted = staged.is_some() || lifts_foreign(&self.cited);
        if !lifted {
            if let Some(found) = self.foreign_session().or_else(|| self.other_writers()).or_else(|| self.unclaimed_staged()) {
                return Some(found);
            }
        }
        self.warn_bare();
        if let Some(found) = self.repo_rules() {
            return Some(found);
        }
        let (clash, unavailable) = records::id_integrity(&self.repo, &self.changed);
        if let Some(why) = unavailable {
            self.notes.push_str(&say_once(self.repo.env, self.writer.session, &why).unwrap_or_default());
        }
        if let Some(found) = clash {
            return Some(found);
        }
        records::directives(&self.repo, &self.changed, &|f| self.excluded("directive-enforced", f), &|| self.footer("directive-enforced"))
            .or_else(|| records::evidence_floor(&self.repo, &self.changed))
            .or_else(|| self.citation())
    }

    /// An unread call takes whatever the index holds.
    fn log_provenance(&self) {
        let unread = self.spec == Spec::Tree;
        let staged = if unread { self.repo.lines(&STAGED).unwrap_or_default() } else { Vec::new() };
        let paths = if unread { &staged } else { &self.changed };
        let from_worktree = |f: &str| !unread && self.from_worktree(f);
        provenance::log(&self.repo, &self.turns, paths, &from_worktree, self.call.payload.session_id(), self.call.clock.now_ms);
    }

    fn judge(mut self) -> Answer {
        let message_problem = if self.message_file.is_empty() || self.excluded("commit-message-file", &self.message_file) {
            String::new()
        } else {
            let writer = writer_id(self.writer.session, self.writer.agent);
            message_file_problem(&self.turns, &self.message_file, &writer, &self.footer("commit-message-file"), &self.call.cwd)
        };
        if !message_problem.is_empty() {
            return Answer::refuse(message_problem).note(&self.notes);
        }
        self.changed = match self.change_set() {
            Ok(changed) => changed,
            Err(why) => return Answer::refuse(unanswered(&why)).note(&self.notes),
        };
        if self.changed.is_empty() {
            return Answer::pass().note(&self.notes);
        }
        if is_data_repo(self.repo.root, self.repo.env) {
            let spanned = data_projects_spanned(&self.changed);
            if spanned.len() > 1 {
                let mut lines = vec![String::new(), format!("BLOCKED: this commit spans {} project subtrees of the shared workflow-data repo.", spanned.len()), String::new()];
                lines.extend(spanned.iter().map(|n| format!("  projects/{n}")));
                lines.extend(
                    [
                        "",
                        "Another session's in-flight edits would be published under this commit's label.",
                        "Commit ONE project subtree at a time:",
                        "  git -C <data-repo> add    -- projects/<name>",
                        "  git -C <data-repo> commit -m \"<msg>\" -- projects/<name>",
                        "",
                    ]
                    .map(str::to_string),
                );
                return Answer::refuse(lines.join("\n")).note(&self.notes);
            }
        }
        if !adopted(self.repo.root) {
            return Answer::pass().note(&self.notes);
        }
        let mut answer = match self.refusal() {
            Some(found) => Answer::refuse(found),
            None => {
                self.log_provenance();
                Answer::pass()
            }
        }
        .note(&self.notes);
        for (check, error) in self.faults {
            answer = answer.fault(check, error);
        }
        answer
    }
}

fn lifts_foreign(cited: &str) -> bool {
    let lower = cited.to_ascii_lowercase();
    lower.match_indices("[commit-foreign:").any(|(at, tag)| {
        let rest = lower[at + tag.len()..].trim_start();
        !rest.starts_with(']') && rest.contains(']')
    })
}

/// The answer when the judgement ran out of time or crashed: a commit of an adopted repo waits.
pub fn unjudged(call: &Call) -> Answer {
    let start = payload_start_dir(call.payload.value(), &call.cwd);
    let commit = commit_call(call.payload.command(), shell_of_tool(call.payload.tool_name()), start, &call.env);
    if !commit.is_some_and(|found| adopted(&git_root(&found.dir, &call.env))) {
        return Answer::pass();
    }
    Answer::refuse("\nBLOCKED: this commit could not be checked: the commit gate did not finish. Run the commit again; if it is refused again, commit fewer files at once.\n")
}

pub fn judge(call: &Call) -> Answer {
    let env = &call.env;
    let command = call.payload.command();
    let shell = shell_of_tool(call.payload.tool_name());
    let start = payload_start_dir(call.payload.value(), &call.cwd);
    let commit = commit_call(command, shell, start, env);
    let typed = same_command_adds(command, shell, start, env);
    let whole = typed.iter().find(|add| [EVERYTHING, WHOLE_TREE].contains(&add.path.as_str()));
    let dir = match (&commit, whole) {
        (Some(found), _) => found.dir.clone(),
        (None, Some(add)) => add.dir.clone(),
        (None, None) => return Answer::pass(),
    };
    let root = git_root(&dir, env);
    let repo = Repo { root: &root, env };
    // An add in another repo, as the submodule's before its pointer moves, stages nothing here.
    let adds = unique(typed.iter().filter(|add| git_root(&add.dir, env) == root).map(|add| from_root(&root, &add.dir, &add.path, env)));
    let tree_wide = adds.iter().any(|a| a == WHOLE_TREE);
    let data = is_data_repo(&root, env);
    let warning = if tree_wide && data { TREE_ADD_WARNING } else { "" };
    let Some(commit) = commit else { return Answer::pass().note(warning) };

    let turns = turns_of(call);
    let session = call.payload.session_id();
    let agent = call.agent();
    let writer = Writer {
        holders: Holders { dir: holders_dir(env) },
        tree: &root,
        session,
        agent: &agent,
        now_ms: call.clock.now_ms,
        env,
    };
    // A commit inside a submodule marks its pointer as this writer's in the superproject.
    record_submodule_activity(&turns, &root, session, env);
    claim_submodule_pin(&writer, &root, call.payload.text("agent_type"));
    if !adopted(&root) && !data {
        return Answer::pass().note(warning);
    }
    let said = message(command, shell, &dir, env);
    Commit {
        call,
        repo,
        turns,
        writer,
        command,
        shell,
        spec: commit_spec(&commit),
        adds,
        changed: Vec::new(),
        cited: format!("{command}\n{}", said.text),
        message_file: said.path,
        unreadable: said.unreadable,
        notes: warning.to_string(),
        faults: Vec::new(),
        dir,
    }
    .judge()
}
