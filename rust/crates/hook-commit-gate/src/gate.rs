//! The commit's repo and file set, and each rule asked of it in the order hooks/commit-gate.mjs asks them.

use std::time::Duration;

use hook_core::{Answer, Call};
use hook_dispatch_rules::commit_cite_keys::foreign_cite_problem;
use hook_file_rules::data_repo::{data_projects_spanned, is_data_repo};
use hook_file_rules::gitlinks::gitlink_paths_by;
use hook_file_rules::message_file_owner::message_file_problem;
use kit_base::jspath::{resolve, Style};
use kit_base::local_files::{exists, is_file};
use kit_base::local_path::leads_away;
use kit_base::paths::{adopted, git_root};
use kit_base::Env;
use kit_shell::deeper_commands::{may_act_elsewhere, runs_deeper, TOO_DEEP_MESSAGE};
use kit_shell::hits::git_calls::commit_calls;
use kit_shell::shell_cwd::payload_start_dir;
use kit_shell::shell_segments::shell_of_tool;
use kit_store::cache::say_once;
use kit_store::checkout_holder::{holders_dir, Holders};
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::hand_writes::pending::pending_hand_writes;
use kit_store::frameworks::hand_writes::pending::index_holds_other;
use kit_store::frameworks::hand_writes::{hold_kinds, hold_remedy};

const STAGED_OTHER: &str = "  (the index holds bytes that neither the working file nor the last commit has, as a partial `git add` or `git apply --cached` leaves it: `git add` the file to commit it whole)";
use kit_store::frameworks::path_overlap::overlaps;
use kit_store::frameworks::turn_writes::record_submodule_activity;
use kit_store::tool_writes::writer_id;
use kit_store::turn_state::TurnStore;
use tree_changes::turns_of;

use crate::claims::{claim_submodule_pin, Writer};
use crate::commits::{commits, Spec, Typed};
use crate::named_folder::{is_unwritten, REFUSAL};
use crate::parse::{from_root, message, pathspec_files, plain_commit_paths, same_command_adds, Add, EVERYTHING, WHOLE_TREE};
use crate::pins::{restored_message, unnamed_message, Pins};
use crate::repo::{unanswered, Repo, HEAD, STAGED};
use crate::staged_patch::{self, Staged, ROUTE};
use crate::{coverage, docs, provenance, records, unchecked};

const CODE: &str = "ts tsx js jsx mjs cjs rs py go java rb php cs swift kt c cc cpp cxx h hpp css scss sass less vue svelte sql";
/// Kept of the gate's time to say which git took the rest.
const ANSWER_TIME: Duration = Duration::from_secs(2);
/// Paths listed before a list collapses to "+N more".
pub const MAX_SHOWN: usize = 10;

fn unique(lists: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    lists.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

pub fn more(count: usize) -> Option<String> {
    (count > MAX_SHOWN).then(|| format!("  +{} more", count - MAX_SHOWN))
}

const TEMP_MAKER: &str = "mktemp";
const TEMP_REPO_WAY: &str = "\nA commit in a folder the same command makes is judged in the folder the command starts in, however its steps are joined. Make a throwaway repository inside a test or a script file, or make its folder in one call and commit in a call of its own: `git -C <its full path> commit`, the path written out.\n";
const UNTOLD: &str = "\nWhich files this commit takes cannot be told from the command, so it was judged by every changed file here. Name them after `--`.\n";
const TREE_ADD_WARNING: &str = "\n⚠ tree-wide `git add` in the shared workflow-data repo (claude-kit-data).\n\n  -A / . stage the WHOLE repo regardless of cwd, so this sweeps every other\n  project's subtree — including a live session's half-written edits — into your commit.\n\n  Add by explicit pathspec instead:\n    git -C <data-repo> add -- projects/<name>\n";

pub struct Commit<'a> {
    pub call: &'a Call,
    pub repo: Repo<'a>,
    pub turns: TurnStore,
    pub writer: Writer<'a>,
    command: &'a str,
    shell: &'static str,
    dir: String,
    pub spec: Spec,
    pub adds: Vec<String>,
    pub changed: Vec<String>,
    cited: String,
    message_file: String,
    unreadable: String,
    /// What the agent reads with the commit, refused or not.
    pub notes: String,
    /// What it reads with one that goes on alone.
    told: Option<String>,
    /// The index and nothing beside it, with no path named.
    is_bare: bool,
}

impl Commit<'_> {
    pub fn footer(&self, check: &str) -> String {
        exclude_footer(check, &self.call.transcript())
    }

    pub fn excluded(&self, check: &str, file: &str) -> bool {
        path_excluded(self.repo.root, check, file)
    }

    fn from_worktree(&self, file: &str) -> bool {
        self.spec != Spec::Staged || self.adds.iter().any(|a| a == ".") || overlaps(&self.adds, &[file])
    }

    /// What the commit takes cannot be told from its words, so it is judged by all it could take.
    fn judges_whole_tree(&self) -> bool {
        matches!(self.spec, Spec::Untold | Spec::Unread)
    }

    pub fn message_arg(&self) -> String {
        if self.message_file.is_empty() { "-m \"<message>\"".to_string() } else { format!("-F \"{}\"", self.message_file) }
    }

    /// The paths typed after the commit, from the repo's root; none for a commit of the index or of everything.
    pub fn named(&self) -> Vec<String> {
        let Spec::Paths(paths) = &self.spec else { return Vec::new() };
        paths.iter().map(|path| from_root(self.repo.root, &self.dir, path, self.repo.env)).collect()
    }

    /// The files the commit takes, or what git said when it could not list them.
    fn change_set(&self) -> Result<Vec<String>, String> {
        let repo = &self.repo;
        let ask = |args: &[&str]| repo.ask(args);
        if let Spec::Paths(_) = self.spec {
            return pathspec_files(&self.named(), &ask);
        }
        let mut lists = Vec::new();
        let is_whole_tree = self.judges_whole_tree();
        if is_whole_tree || self.spec == Spec::All {
            lists.push(repo.lines(&[&["diff", "--name-only"], repo.head()].concat())?);
        }
        lists.push(repo.lines(&STAGED)?);
        if is_whole_tree {
            lists.push(repo.lines(&["ls-files", "--others", "--exclude-standard"])?);
        } else if !self.adds.is_empty() {
            lists.push(pathspec_files(&self.adds, &ask)?);
        }
        Ok(unique(lists.into_iter().flatten()))
    }

    fn pins(&mut self) -> Option<String> {
        let links = gitlink_paths_by(self.repo.root, &|dir, args| self.repo.git_in(dir, args));
        let from_worktree = |f: &str| self.from_worktree(f);
        let pins = Pins { repo: &self.repo, message: &self.cited, from_worktree: &from_worktree };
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
        // Every marked path is asked, whatever the command's form: none is taken to say what the commit holds.
        let tree = records::Tree::new(self.repo.env, &self.repo);
        let mut held = match pending_hand_writes(&self.turns, root, session, &tree, self.call.clock.now_ms) {
            Ok(held) => held,
            Err(why) => return Some(unanswered(&why)),
        };
        held.retain(|f| !self.excluded("source-shell-write", f));
        if let Some(named) = self.files_of_a_plain_commit() {
            held.retain(|f| named.contains(f));
        }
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
                // What is staged explains the hold better than how the path came to be marked.
                _ if index_holds_other(&tree, root, path) == Ok(true) => STAGED_OTHER,
                "unjudged" => "  (changed since a shell call the hand-write check could not finish)",
                _ => "",
            };
            format!("  {path}{note}")
        }));
        lines.extend(more(held.len()));
        lines.push(String::new());
        lines.push("Edit and Write run the pre-write checks (file length, comment prose, literals) that a shell write skips.".to_string());
        lines.extend(hold_remedy(kinds.iter().any(|(_, kind)| *kind == "codex")).into_iter().map(str::to_string));
        lines.push("A marked file's staged copy and working file are judged as they stand now: stage it in one call, commit in the next.".to_string());
        lines.push("Only a bash command that is one `git commit [-q] [-m|-F <value>] -- <relative files>` leaves out the marked files it does not name; `cd <folder> &&` before it, `git -C <folder>` and a pipe into tail, head, grep, cut, cat or wc may stand with it.".to_string());
        lines.push(String::new());
        Some(lines.join("\n") + &self.footer("source-shell-write"))
    }

    /// From the root, the files a plain `git commit … -- <files>` names; None, so that every marked path is held, for
    /// any other command and for one naming anything but a file under the root, on disk or removed since the last commit.
    fn files_of_a_plain_commit(&self) -> Option<Vec<String>> {
        let committed = |below: &str| {
            let kind = self.repo.ask(&["cat-file", "-t", &format!("{HEAD}:{below}")]);
            kind.ok && kind.out.trim() == "blob"
        };
        let file = |path: &str| {
            let at = resolve(Style::native(), &self.dir, &[path]);
            let below = from_root(self.repo.root, &self.dir, path, self.repo.env);
            let found = !below.starts_with("..") && (is_file(&at) || (!exists(&at) && !leads_away(&at) && committed(&below)));
            found.then_some(below)
        };
        plain_commit_paths(self.command, self.shell)?.into_iter().map(file).collect()
    }

    fn unchecked(&mut self) -> Option<String> {
        let held = unchecked::held(self.call, &self.turns, self.repo.root, &self.changed, &|f| self.from_worktree(f));
        for warning in held.warnings {
            self.notes.push_str(&warning);
            self.notes.push('\n');
        }
        (!held.refusal.is_empty()).then_some(held.refusal)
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
            bare: self.is_bare,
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
        self.told = coverage::untested_changes(&self.repo, &self.changed, &self.cited, &|f| self.excluded("crate-test-coverage", f));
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

    /// A call whose files cannot be told is logged by what the index holds.
    fn log_provenance(&self) {
        let unread = self.judges_whole_tree();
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
            return Answer::refuse(message_problem).warn(&self.notes);
        }
        self.changed = match self.change_set() {
            Ok(changed) => changed,
            Err(why) => return Answer::refuse(unanswered(&why)).warn(&self.notes),
        };
        if self.changed.is_empty() {
            // A path git treats as unchanged is listed by nothing, so the marks are still asked.
            let held = adopted(self.repo.root).then(|| self.hand_writes()).flatten();
            return held.map_or_else(Answer::pass, Answer::refuse).warn(&self.notes);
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
                return Answer::refuse(lines.join("\n")).warn(&self.notes);
            }
        }
        if !adopted(self.repo.root) {
            return Answer::pass().warn(&self.notes);
        }
        let found = self.refusal();
        // What was found on a part answer may be wrong too.
        let answer = match self.repo.unread().map(|why| unanswered(&why)).or(found) {
            Some(refusal) if self.judges_whole_tree() => Answer::refuse(refusal + UNTOLD),
            Some(refusal) => Answer::refuse(refusal),
            None => {
                self.log_provenance();
                Answer { context: self.told.take(), ..Answer::pass() }
            }
        };
        answer.warn(&self.notes)
    }
}

fn lifts_foreign(cited: &str) -> bool {
    let lower = cited.to_ascii_lowercase();
    lower.match_indices("[commit-foreign:").any(|(at, tag)| {
        let rest = lower[at + tag.len()..].trim_start();
        !rest.starts_with(']') && rest.contains(']')
    })
}

/// The refusal of a commit that stands deeper in the line than commands are read: its files are not known, nor its folder
/// where the line names another.
fn hidden(command: &str, shell: &str, start: &str, env: &Env) -> Option<Answer> {
    let is_hidden = runs_deeper(command, shell, &[("git", &["commit"])]) && (may_act_elsewhere(command) || adopted(&git_root(start, env)));
    is_hidden.then(|| Answer::refuse(format!("\nBLOCKED: what this git commit takes cannot be told. {TOO_DEEP_MESSAGE}\n")))
}

/// The answer when the judgement ran out of time or crashed: a commit of an adopted repo waits.
pub fn unjudged(call: &Call) -> Answer {
    let start = payload_start_dir(call.payload.value(), &call.cwd);
    let (command, shell) = (call.payload.command(), shell_of_tool(call.payload.tool_name()));
    if is_unwritten(command, shell) {
        return Answer::refuse(REFUSAL);
    }
    if let Some(refusal) = hidden(command, shell, start, &call.env) {
        return refusal;
    }
    let commits = commit_calls(command, shell, start, &call.env);
    if !commits.iter().any(|found| (found.unparsed && may_act_elsewhere(command)) || adopted(&git_root(&found.dir, &call.env))) {
        return Answer::pass();
    }
    Answer::refuse("\nBLOCKED: this commit could not be checked: the commit gate did not finish. Run the commit again; if it is refused again, commit fewer files at once.\n")
}

/// The command's adds as the repo at `root` names them, and the warning of one that takes the whole shared data repo.
fn adds_in(root: &str, typed: &[Add], env: &Env) -> (Vec<String>, &'static str) {
    // An add in another repo, as the submodule's before its pointer moves, stages nothing here.
    let adds = unique(typed.iter().filter(|add| git_root(&add.dir, env) == root).map(|add| from_root(root, &add.dir, &add.path, env)));
    let is_swept = adds.iter().any(|a| a == WHOLE_TREE) && is_data_repo(root, env);
    (adds, if is_swept { TREE_ADD_WARNING } else { "" })
}

/// Each commit of the command by itself, up to the first that is refused.
pub fn judge(call: &Call) -> Answer {
    let env = &call.env;
    let command = call.payload.command();
    let shell = shell_of_tool(call.payload.tool_name());
    if is_unwritten(command, shell) {
        return Answer::refuse(REFUSAL);
    }
    let start = payload_start_dir(call.payload.value(), &call.cwd);
    if let Some(refusal) = hidden(command, shell, start, env) {
        return refusal;
    }
    let typed = same_command_adds(command, shell, start, env);
    let commits = commits(command, shell, start, env);
    if commits.is_empty() {
        let whole = typed.iter().find(|add| [EVERYTHING, WHOLE_TREE].contains(&add.path.as_str()));
        return whole.map_or_else(Answer::pass, |add| Answer::pass().warn(adds_in(&git_root(&add.dir, env), &typed, env).1));
    }
    let mut passed = Answer::pass();
    for commit in commits {
        let answer = judge_one(call, command, shell, &typed, commit);
        if let Some(refusal) = answer.refusal {
            let way = if command.contains(TEMP_MAKER) { TEMP_REPO_WAY } else { "" };
            return Answer { warnings: passed.warnings + &answer.warnings, refusal: Some(refusal + way), ..answer };
        }
        if !passed.warnings.contains(&answer.warnings) {
            passed = passed.warn(&answer.warnings);
        }
        if let Some(told) = answer.context {
            passed = passed.context(told);
        }
    }
    passed
}

fn judge_one(call: &Call, command: &str, shell: &'static str, typed: &[Add], commit: Typed) -> Answer {
    let env = &call.env;
    let Typed { dir, spec, included, words } = commit;
    let root = git_root(&dir, env);
    let repo = Repo::new(&root, env, call.deadline.checked_sub(ANSWER_TIME).unwrap_or(call.deadline));
    let (mut adds, warning) = adds_in(&root, typed, env);
    let is_bare = spec == Spec::Staged && included.is_empty();
    // `--include` stages its paths, as an add of them would.
    adds.extend(included.iter().map(|path| from_root(&root, &dir, path, env)));
    let data = is_data_repo(&root, env);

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
        return Answer::pass().warn(warning);
    }
    let said = message(&words, &dir, env);
    Commit {
        call,
        repo,
        turns,
        writer,
        command,
        shell,
        spec,
        adds,
        changed: Vec::new(),
        cited: format!("{command}\n{}", said.text),
        message_file: said.path,
        unreadable: said.unreadable,
        notes: warning.to_string(),
        told: None,
        is_bare,
        dir,
    }
    .judge()
}
