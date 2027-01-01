//! PreToolUse (Bash|PowerShell): what is sent to other people's repos (hooks/upstream-gate.mjs, KIT-T395), and what a
//! push must not leave behind: an unwired pre-push gate (KIT-T1300), a submodule pointer its remote lacks (KIT-T1363)
//! or one out of step with its checkout (KIT-T1447). Runs in any repo, adopted or not.
//!
//! A command that names no `gh` or `git` with `create`, `comment` or `push` leaves before any file access. Git is
//! started for a submission alone: its remotes, config and history answer, global and system scope included.

use std::panic::resume_unwind;
use std::sync::LazyLock;
use std::thread::ScopedJoinHandle;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_file_rules::gitlinks::gitlink_paths_by;
use hook_file_rules::push_drift::{drift_message, submodule_drift};
use hook_file_rules::push_hooks::{push_hook_status, wire_command, HookStatus};
use hook_file_rules::push_pins::{unpushed_pin_message, unpushed_pins_in};
use kit_base::jspath::{join, slashed, Style};
use kit_base::local_files::exists;
use kit_base::paths::git_root;
use kit_shell::continued_lines::readings;
use kit_shell::deeper_commands::{unsplit, TOO_DEEP_MESSAGE};
use kit_shell::shell_segments::{segments, shell_of_tool, AMBIGUOUS_MESSAGE};
use kit_store::exclusions::{exclude_footer, marker_excluded_lines, path_excluded};
use regex::Regex;

mod asked;
mod policy;
mod target;

use asked::Asked;
use policy::{is_own_slug, leads_submission, policy_token, runs_submission, submissions, without_token, Found, CLAUDE_TRAILER, PUSH};
use target::read_git;

pub const CHECK: &dyn Check = &UpstreamGate;

pub struct UpstreamGate;

const CHECK_ID: &str = "upstream-policy";
const WIRING_CHECK_ID: &str = "pre-push-wired";
const PIN_CHECK_ID: &str = "push-pin";
const DRIFT_CHECK_ID: &str = "push-drift";
const BEVY_POLICY: &str = "https://bevy.org/learn/contribute/policies/ai/";
/// A push asks git for its remotes, its hooks and its submodules.
const PUSH_BUDGET: Budget = Budget { ms: 3000, starts: 16 };

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)(?:gh|git)(?:\.exe)?(?-u:\b)"));
static VERB: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)(?:create|comment|push)(?-u:\b)"));

fn may_submit(command: &str) -> bool {
    let named = |text: &str| {
        (text.contains("gh") || text.contains("git"))
            && ["create", "comment", "push"].iter().any(|word| text.contains(word))
            && TOOL.is_match(text)
            && VERB.is_match(text)
    };
    named(command) || named(&unsplit(command))
}

fn policy_hint(slug: &str) -> String {
    let owner = slug.split('/').next().unwrap_or("").to_lowercase();
    let known = if owner == "bevyengine" { format!("\n  Known policy for {owner}: {BEVY_POLICY}") } else { String::new() };
    [
        format!("  Read the target's contribution rules and AI policy before anything is submitted to {slug}:"),
        "    CONTRIBUTING.md, .github/CONTRIBUTING.md, docs/CONTRIBUTING.md, docs/AI*, docs/policies/,".to_string(),
        format!("    CODE_OF_CONDUCT.md, the project site's contribute/policies pages.{known}"),
    ]
    .join("\n")
}

fn no_token(sub: &Found) -> String {
    [
        "",
        &format!("BLOCKED: {} to {}, a repo outside the account of record (KIT-T395).", sub.kind, sub.slug),
        "",
        &policy_hint(&sub.slug),
        "",
        "Where the policy bans AI authorship or AI-written prose (Bevy does: bevyengine/bevy#26045",
        "was closed on 2026-10-07 for a Claude Co-Authored-By trailer and AI-written PR text), the",
        "submission is the maintainer's own: the commit authored by him with no Claude trailer, the",
        "prose in his words. Claude explains the code to him; Claude does not write the submission.",
        "",
        "Then state it in the command (a trailing shell comment works):",
        "  [upstream-policy-read: <url or path of the policy you read>; ai-allowed: yes|no]",
        "",
    ]
    .join("\n")
}

fn ai_found(sub: &Found, hits: &[String]) -> String {
    let mut lines = vec![String::new(), format!("BLOCKED: {} to {} declares ai-allowed: no, but AI attribution is present (KIT-T395).", sub.kind, sub.slug)];
    lines.extend(hits.iter().map(|hit| format!("  {hit}")));
    lines.extend([
        String::new(),
        "Hand the submission to the maintainer: the commits re-authored by him without the Claude".to_string(),
        "trailer, the title and body in his own words.".to_string(),
        String::new(),
    ]);
    lines.join("\n")
}

fn unchecked(sub: &Found, why: &str) -> String {
    format!("\nBLOCKED: this {} could not be checked, and a submission that cannot be checked is refused (KIT-T395): {why}\n", sub.kind)
}

/// True for a submission that publishes commits.
fn publishes(sub: &Found) -> bool {
    sub.kind == PUSH || sub.kind == "gh pr create"
}

/// The heads of the commits a push or PR would publish that carry a Claude trailer: those on no branch of the target's
/// remote.
fn trailered_commits(sub: &Found, call: &Call) -> Result<Vec<String>, String> {
    let remotes_arg;
    let mut args = vec!["log", "--format=%h %s%x01%B%x02"];
    if sub.remote.is_empty() {
        args.push("@{u}..HEAD");
    } else {
        remotes_arg = format!("--remotes={}", sub.remote);
        args.extend(["HEAD", "--not", &remotes_arg]);
    }
    Ok(read_git(&args, &sub.dir, &call.env)?
        .split('\u{2}')
        .filter_map(|commit| {
            let (head, body) = commit.trim().split_once('\u{1}')?;
            CLAUDE_TRAILER.is_match(body).then(|| format!("commit {head}"))
        })
        .collect())
}

struct Gate<'a> {
    call: &'a Call,
    transcript: String,
}

impl Gate<'_> {
    fn footer(&self, check: &str) -> String {
        exclude_footer(check, &self.transcript)
    }

    /// The refusal of a submission to a repo of someone else's; `notes` gathers what a cleared one still has to hear.
    fn policy(&self, command: &str, found: &[Found], notes: &mut String) -> Option<String> {
        let env = &self.call.env;
        let token = policy_token(command);
        let foreign = |s: &&Found| if s.slug.is_empty() { s.unchecked.is_some() } else { !is_own_slug(&s.slug, env) };
        for sub in found.iter().filter(foreign) {
            if path_excluded(&git_root(&sub.dir, env), CHECK_ID, &sub.slug) {
                continue;
            }
            if let Some(why) = &sub.unchecked {
                return Some(unchecked(sub, why) + &self.footer(CHECK_ID));
            }
            let Some(ai_allowed) = token else { return Some(no_token(sub) + &self.footer(CHECK_ID)) };
            if ai_allowed {
                continue;
            }
            let mut hits = match trailered_commits(sub, self.call) {
                Ok(hits) => hits,
                Err(why) if publishes(sub) => return Some(unchecked(sub, &why) + &self.footer(CHECK_ID)),
                Err(_) => Vec::new(),
            };
            if CLAUDE_TRAILER.is_match(&without_token(command)) {
                hits.push("the command text carries Claude attribution".to_string());
            }
            if !hits.is_empty() {
                return Some(ai_found(sub, &hits) + &self.footer(CHECK_ID));
            }
            notes.push_str(&format!(
                "upstream-policy: {} to {} is ai-allowed: no. The title, body and comments must be the maintainer's own words.\n",
                sub.kind, sub.slug
            ));
        }
        None
    }

    fn wiring_block(&self, lines: &[String]) -> String {
        format!("\nBLOCKED: {}\n{}", lines.join("\n"), self.footer(WIRING_CHECK_ID))
    }

    /// A push of a repo whose tracked pre-push gate git is not set to run, or whose wiring cannot be checked.
    fn wiring(&self, dirs: &[&str]) -> Option<String> {
        let env = &self.call.env;
        for dir in dirs {
            let checked = push_hook_status(dir, env).and_then(|status| match status {
                HookStatus::Unwired { top, hook_dir } => wire_command(&top, hook_dir).map(|wire| Some((top, hook_dir, wire))),
                HookStatus::Nothing | HookStatus::Wired { .. } => Ok(None),
            });
            let unwired = match checked {
                Ok(unwired) => unwired,
                Err(error) => {
                    return Some(self.wiring_block(&[format!(
                        "the pre-push wiring of {dir} could not be checked, and a check that cannot complete refuses (KIT-T1300): {error}"
                    )]));
                }
            };
            let Some((top, hook_dir, wire)) = unwired else { continue };
            if path_excluded(&top, WIRING_CHECK_ID, hook_dir) {
                continue;
            }
            return Some(self.wiring_block(&[
                format!("this git push would run no pre-push gate (KIT-T1300): {} tracks {hook_dir}/pre-push, but core.hooksPath does not point at it and", slashed(&top)),
                "the git dir has no pre-push hook, so git skips the gate. Wire it once, then push:".to_string(),
                format!("  {wire}"),
            ]));
        }
        None
    }

    /// A push of a superproject whose submodule pointers name an unpushed commit, or not the one checked out.
    fn submodules(&self, command: &str, dirs: &[&str]) -> Option<String> {
        let env = &self.call.env;
        let asked = Asked::new(env);
        let ask = |dir: &str, args: &[&str]| asked.ask(dir, args);
        let unread = |check: &str| {
            asked.failure().map(|why| {
                format!("\nBLOCKED: the submodule pointers of this push could not be checked, and a push that cannot be checked is refused (KIT-T1363): {why}\n{}", self.footer(check))
            })
        };
        let repos: Vec<(String, Vec<String>)> = dirs
            .iter()
            .map(|dir| git_root(dir, env))
            .filter(|top| !top.is_empty())
            .map(|top| {
                let links = gitlink_paths_by(&top, &ask);
                (top, links)
            })
            .filter(|(_, links)| !links.is_empty())
            .collect();
        for (top, links) in &repos {
            for path in links {
                let sub = join(Style::native(), &[top, path]);
                if exists(&join(Style::native(), &[&sub, ".git"])) {
                    asked.ask_ahead(&[(top, &["ls-tree", "HEAD", "--", path]), (&sub, &["rev-parse", "HEAD"]), (&sub, &["remote"])]);
                }
            }
            let mut pins = unpushed_pins_in(top, links, &ask, env);
            pins.retain(|pin| !path_excluded(top, PIN_CHECK_ID, &pin.path));
            if !pins.is_empty() {
                return Some(unpushed_pin_message(top, &pins, &self.footer(PIN_CHECK_ID)));
            }
        }
        let marks = marker_excluded_lines(command, DRIFT_CHECK_ID);
        if marks.whole_file || !marks.lines.is_empty() {
            return unread(PIN_CHECK_ID);
        }
        for (top, links) in &repos {
            let mut drifts = submodule_drift(top, links, &ask, env);
            drifts.retain(|d| !path_excluded(top, DRIFT_CHECK_ID, &d.path));
            if !drifts.is_empty() {
                return Some(drift_message(top, &drifts, &self.footer(DRIFT_CHECK_ID)));
            }
        }
        unread(PIN_CHECK_ID)
    }

    fn judge(&self, command: &str) -> Answer {
        let marks = marker_excluded_lines(command, CHECK_ID);
        let marked = marks.whole_file || !marks.lines.is_empty();
        let unmatched = |why: &str| {
            Answer::refuse(format!(
                "\nBLOCKED: a gh or git submission cannot be matched to its target repo (KIT-T395). {why}\n{}",
                self.footer(CHECK_ID)
            ))
        };
        let shell = shell_of_tool(self.call.payload.tool_name());
        if !marked && segments(command, "").ambiguous() && leads_submission(command) {
            return unmatched(AMBIGUOUS_MESSAGE);
        }
        let read = submissions(command, shell, &self.call.cwd, &self.call.env);
        if !marked && read.hides_one() {
            return unmatched(TOO_DEEP_MESSAGE);
        }
        let found = read.found;
        let mut notes = String::new();
        let dirs: Vec<&str> = found.iter().filter(|s| s.kind == PUSH).map(|s| s.dir.as_str()).collect();
        // Side by side, for the time git takes on a loaded machine; the first refusal in this order is the answer.
        let refusal = std::thread::scope(|scope| {
            let wiring = scope.spawn(|| self.wiring(&dirs));
            let submodules = scope.spawn(|| self.submodules(command, &dirs));
            let policy = if marked { None } else { self.policy(command, &found, &mut notes) };
            // A crash there is the check's own, which refuses the push.
            let ended = |part: ScopedJoinHandle<Option<String>>| part.join().unwrap_or_else(|crash| resume_unwind(crash));
            policy.or_else(|| ended(wiring)).or_else(|| ended(submodules))
        });
        match refusal {
            Some(text) => Answer::refuse(notes + &text),
            None if notes.is_empty() => Answer::pass(),
            // The reminder of a cleared submission goes to the agent; a note on a passing call reaches nobody.
            None => Answer::pass().context(notes.trim_end()),
        }
    }
}

impl Check for UpstreamGate {
    fn name(&self) -> &'static str {
        "upstream-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn budget_for(&self, call: &Call) -> Budget {
        if may_submit(call.payload.command()) { PUSH_BUDGET } else { Budget::ORDINARY }
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !may_submit(command) {
            return Ok(Answer::pass());
        }
        Ok(Gate { call, transcript: call.transcript() }.judge(command))
    }

    /// Past the limit or after a crash a submission is refused; any other command passes.
    fn at_limit(&self, call: &Call) -> Answer {
        let command = call.payload.command();
        let submits = || runs_submission(command) || readings(command, shell_of_tool(call.payload.tool_name())).iter().any(|text| runs_submission(text));
        if !may_submit(command) || !submits() {
            return Answer::pass();
        }
        Answer::refuse(format!(
            "\nBLOCKED: a gh or git submission could not be checked (check-id {CHECK_ID}): git was too slow for the check's time limit, as on a loaded machine, or the check crashed (KIT-T395). Nothing is known to be wrong with the command. Run it again.\n"
        ))
    }
}
