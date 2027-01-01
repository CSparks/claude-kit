//! Which commands submit work to another repo, and whether the command carries the policy-read token
//! (hooks/lib/upstream-policy.mjs, KIT-T395).

use std::sync::LazyLock;

use hook_file_rules::branch_ops::tokenize;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, WalkOptions};
use kit_shell::folder_moves::{enters_directory, folders_per_segment, git_folders};
use kit_shell::git_subcommand::git_command;
use kit_shell::deeper_commands::{inner_runs, joined_lines, Deeper};
use kit_shell::lead_command_walk::{cleaned, command_runs};
use kit_shell::shell_segments::{blind_segments, segments, to_path};
use regex::Regex;

use crate::target::{gh_default, named, push_target};

const DEFAULT_OWNERS: &str = "CSparks";
const GH_SUBMIT: [(&str, &str); 4] = [("pr", "create"), ("issue", "create"), ("pr", "comment"), ("issue", "comment")];
pub const PUSH: &str = "git push";

pub fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\[upstream-policy-read:\s*([^\];]*[^\];\s])\s*;\s*ai-allowed:\s*(yes|no)\s*\]"));
static TOKEN_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[upstream-policy-read:[^\]]*\]"));
pub static CLAUDE_TRAILER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?im)^(?:co-authored-by:\s*claude(?-u:\b)|claude-session:)|noreply@anthropic\.com|generated with \[?claude code|claude\.ai/code/session")
});
static URL_SLUG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^https?://[^/\s]+/([^/\s]+)/([^/\s]+)/(?:pull|issues)/"));
static SUBMISSION_TEXT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u:\b)(?:gh|git)(?:\.exe)?(?-u:\b)[\s\S]*(?-u:\b)(?:create|comment|push)(?-u:\b)"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static EXE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.exe$"));

/// Whether the command states the target's policy was read; the value is `ai-allowed`.
pub fn policy_token(command: &str) -> Option<bool> {
    TOKEN.captures(command).map(|m| m[2].eq_ignore_ascii_case("yes"))
}

pub fn without_token(command: &str) -> String {
    TOKEN_SPAN.replace(command, "").into_owned()
}

pub fn is_own_slug(slug: &str, env: &Env) -> bool {
    let owner = slug.split('/').next().unwrap_or("").to_lowercase();
    let owners = env.non_empty("CLAUDE_KIT_OWN_OWNERS").unwrap_or(DEFAULT_OWNERS);
    owners.split(',').map(|s| s.trim().to_lowercase()).any(|own| !own.is_empty() && own == owner)
}

fn bare(word: &str) -> &str {
    word.trim_matches(['"', '\''])
}

/// Whether a piece of `command`, cut on every operator whatever the quoting, has git or gh as its command word with a
/// submission word after it, or runs another command whose text names one (KIT-T1655).
pub fn leads_submission(command: &str) -> bool {
    any_piece(command, |name, rest| {
        let submits: &[&str] = if name == "git" { &["push"] } else { &["create", "comment"] };
        rest.iter().any(|w| submits.contains(&bare(w)))
    })
}

/// [`leads_submission`] by the subcommand itself, for a command that was not judged: `git commit -m "then push"` is
/// no push.
pub fn runs_submission(command: &str) -> bool {
    any_piece(command, |name, rest| {
        let rest: Vec<String> = rest.iter().map(|w| bare(w).to_string()).collect();
        if name == "git" {
            return git_command(&rest).sub == "push";
        }
        rest.windows(2).any(|pair| GH_SUBMIT.contains(&(pair[0].as_str(), pair[1].as_str())))
    })
}

/// Whether `submits` holds for a git or gh piece of `command`, or another command a piece runs names a submission.
fn any_piece(command: &str, submits: impl Fn(&str, &[String]) -> bool) -> bool {
    blind_segments(command).iter().any(|segment| {
        let text = segment.text.as_str();
        let words = cleaned(&text.split_whitespace().collect::<Vec<_>>());
        if let Some(at) = command_word_index(&words, &WalkOptions::default()) {
            let name = command_name(bare(&words[at])).to_lowercase();
            if name == "git" || name == "gh" {
                return submits(&name, &words[at + 1..]);
            }
        }
        !command_runs(text, "").is_empty() && SUBMISSION_TEXT.is_match(text)
    })
}

/// One `gh` submission or `git push` of a command, whoever owns the target.
pub struct Found {
    /// `gh pr create` and the like, or [`PUSH`].
    pub kind: String,
    pub slug: String,
    pub remote: String,
    pub dir: String,
    /// Why git could not say where it goes, when it could not.
    pub unchecked: Option<String>,
}

/// The submissions read, and whether one may stand deeper than is read.
#[derive(Default)]
pub struct Submissions {
    pub found: Vec<Found>,
    deeper: Deeper,
}

impl Submissions {
    pub fn hides_one(&self) -> bool {
        self.deeper.names(&[("git", &["push"]), ("gh", &["create", "comment"])])
    }
}

/// Every submission of `command`: each segment, then the command strings it runs (`bash -c`, `ssh`, `eval`,
/// substitutions), in every folder the segment may run in. `shell` is the tool's.
pub fn submissions(command: &str, shell: &str, cwd: &str, env: &Env) -> Submissions {
    let mut out = Submissions::default();
    collect(command, shell, cwd, env, &mut out, 0);
    out
}

fn resolve(from: &str, to: &str) -> String {
    jspath::resolve(Style::native(), from, &[to])
}

fn collect(command: &str, shell: &str, cwd: &str, env: &Env, out: &mut Submissions, depth: usize) {
    let mut read = segments(command, "");
    let whole;
    let command = if read.ambiguous() {
        whole = joined_lines(command, shell);
        read = segments(&whole, "");
        whole.as_str()
    } else {
        command
    };
    let parts = read.parts;
    let folders = folders_per_segment(command, &parts, cwd, shell, env, &enters_directory);
    for (segment, folders) in parts.iter().zip(folders) {
        let text = segment.text.trim();
        if text.is_empty() {
            continue;
        }
        for dir in git_folders(folders) {
            let inner = inner_runs(text, "", depth);
            out.deeper.add(inner.deeper);
            for run in inner.runs {
                collect(&run.text, run.shell, &dir, env, out, depth + 1);
            }
            judge_words(tokenize(text, ""), &dir, env, &mut out.found);
        }
    }
}

fn judge_words(mut toks: Vec<String>, dir: &str, env: &Env, out: &mut Vec<Found>) {
    let mut gh_repo = String::new();
    while toks.first().is_some_and(|t| ASSIGNMENT.is_match(t)) {
        if let Some(value) = toks.remove(0).strip_prefix("GH_REPO=") {
            gh_repo = value.to_string();
        }
    }
    let lead = command_word_index(&toks, &WalkOptions::default()).unwrap_or(0);
    toks.drain(..lead);
    if toks.is_empty() {
        return;
    }
    let name = toks.remove(0);
    let bin = EXE.replace(name.rsplit(['\\', '/']).next().unwrap_or(""), "");
    let word = |i: usize| toks.get(i).map(String::as_str).unwrap_or("");
    if bin == "gh" && GH_SUBMIT.contains(&(word(0), word(1))) {
        let mut slug = gh_repo_flag(&toks);
        if slug.is_empty() {
            slug = gh_repo;
        }
        if slug.is_empty() {
            slug = toks.iter().find_map(|t| URL_SLUG.captures(t)).map_or_else(String::new, |m| format!("{}/{}", &m[1], &m[2]));
        }
        let kind = format!("gh {} {}", word(0), word(1));
        let target = if slug.is_empty() { gh_default(dir, env) } else { named(slug, dir, env) };
        out.push(Found { kind, slug: target.slug, remote: target.remote, dir: dir.to_string(), unchecked: target.unchecked });
    } else if bin == "git" {
        let call = git_command(&toks);
        if call.sub != "push" {
            return;
        }
        let dir = call
            .options
            .iter()
            .filter(|option| option.flag == "-C")
            .fold(dir.to_string(), |dir, option| resolve(&dir, &to_path(&option.value, env)));
        let target = push_target(&call.args, &dir, env);
        out.push(Found { kind: PUSH.to_string(), slug: target.slug, remote: target.remote, dir, unchecked: target.unchecked });
    }
}

fn gh_repo_flag(toks: &[String]) -> String {
    for (i, t) in toks.iter().enumerate() {
        if t == "-R" || t == "--repo" {
            return toks.get(i + 1).cloned().unwrap_or_default();
        }
        if let Some(rest) = t.strip_prefix("--repo=") {
            return rest.to_string();
        }
        if let Some(rest) = t.strip_prefix("-R").filter(|r| r.starts_with(|c: char| !c.is_whitespace())) {
            return rest.to_string();
        }
    }
    String::new()
}
