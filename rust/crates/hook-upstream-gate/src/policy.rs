//! Which commands submit work to another repo, which repo that is, and whether the command carries the policy-read
//! token (hooks/lib/upstream-policy.mjs, KIT-T395).

use std::sync::LazyLock;

use hook_file_rules::branch_ops::tokenize;
use kit_base::exec::git;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, WalkOptions};
use kit_shell::git_subcommand::git_command;
use kit_shell::lead_command_walk::{cleaned, command_runs, MAX_NESTING};
use kit_shell::shell_segments::{blind_segments, cd_target, segments, to_path};
use regex::Regex;

const DEFAULT_OWNERS: &str = "CSparks";
const GH_SUBMIT: [(&str, &str); 4] = [("pr", "create"), ("issue", "create"), ("pr", "comment"), ("issue", "comment")];
const GH_REMOTE_RANK: [&str; 3] = ["upstream", "github", "origin"];
const PUSH_OPTS_WITH_VALUE: [&str; 6] = ["-o", "--push-option", "--receive-pack", "--exec", "--repo", "--signed"];
pub const PUSH: &str = "git push";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\[upstream-policy-read:\s*([^\];]*[^\];\s])\s*;\s*ai-allowed:\s*(yes|no)\s*\]"));
static TOKEN_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\[upstream-policy-read:[^\]]*\]"));
pub static CLAUDE_TRAILER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?im)^(?:co-authored-by:\s*claude(?-u:\b)|claude-session:)|noreply@anthropic\.com|generated with \[?claude code|claude\.ai/code/session")
});
static SLUG: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)^(?:[a-z][a-z0-9+.-]*://)?(?:[^@/\s]+@)?[^/:\s]+[/:](?!\d+/)([^/\s]+)/([^/\s#?]+)")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static URL_SLUG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^https?://[^/\s]+/([^/\s]+)/([^/\s]+)/(?:pull|issues)/"));
static PUSH_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^[a-z][a-z0-9+.-]*://|^[^/\\\s]+@[^:\s]+:"));
static SUBMISSION_TEXT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u:\b)(?:gh|git)(?:\.exe)?(?-u:\b)[\s\S]*(?-u:\b)(?:create|comment|push)(?-u:\b)"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static EXE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.exe$"));
static GH_RESOLVED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^remote\.(\S+)\.gh-resolved\s+(\S+)"));

/// Whether the command states the target's policy was read; the value is `ai-allowed`.
pub fn policy_token(command: &str) -> Option<bool> {
    TOKEN.captures(command).map(|m| m[2].eq_ignore_ascii_case("yes"))
}

pub fn without_token(command: &str) -> String {
    TOKEN_SPAN.replace(command, "").into_owned()
}

/// `owner/repo` from a remote URL (https, ssh, scp spelling) or a github.com web URL, else "".
pub fn slug_of(url: &str) -> String {
    let url = url.trim().replace('\\', "/");
    let Ok(Some(found)) = SLUG.captures(&url) else { return String::new() };
    let (Some(owner), Some(repo)) = (found.get(1), found.get(2)) else { return String::new() };
    let repo = repo.as_str();
    let cut = repo.len().saturating_sub(".git".len());
    let repo = if repo.to_ascii_lowercase().ends_with(".git") { &repo[..cut] } else { repo };
    format!("{}/{repo}", owner.as_str())
}

pub fn is_own_slug(slug: &str, env: &Env) -> bool {
    let owner = slug.split('/').next().unwrap_or("").to_lowercase();
    let owners = env.non_empty("CLAUDE_KIT_OWN_OWNERS").unwrap_or(DEFAULT_OWNERS);
    owners.split(',').map(|s| s.trim().to_lowercase()).any(|own| !own.is_empty() && own == owner)
}

#[derive(Clone, Debug)]
pub struct Remote {
    pub name: String,
    pub url: String,
}

pub fn remotes(dir: &str, env: &Env) -> Vec<Remote> {
    let mut seen: Vec<Remote> = Vec::new();
    for line in git(&["remote", "-v"], dir, env).split('\n') {
        let mut words = line.split_whitespace();
        if let (Some(name), Some(url)) = (words.next(), words.next()) {
            if !seen.iter().any(|r| r.name == name) {
                seen.push(Remote { name: name.to_string(), url: url.to_string() });
            }
        }
    }
    seen
}

/// Where a bare `git push` goes, "" when nothing says.
fn default_remote(dir: &str, env: &Env) -> String {
    let branch = git(&["branch", "--show-current"], dir, env).trim().to_string();
    let config = |key: &str| git(&["config", "--get", key], dir, env).trim().to_string();
    let mut found = if branch.is_empty() { String::new() } else { config(&format!("branch.{branch}.pushRemote")) };
    if found.is_empty() {
        found = config("remote.pushDefault");
    }
    if found.is_empty() && !branch.is_empty() {
        found = config(&format!("branch.{branch}.remote"));
    }
    found
}

/// The `gh repo set-default` choice: `owner/repo`, a remote's name, or "".
fn gh_resolved(dir: &str, env: &Env) -> String {
    let out = git(&["config", "--get-regexp", r"^remote\..*\.gh-resolved$"], dir, env);
    GH_RESOLVED
        .captures(out.split('\n').next().unwrap_or(""))
        .map_or_else(String::new, |m| if &m[2] == "base" { m[1].to_string() } else { m[2].to_string() })
}

/// The repo a submission goes to, and the name of its remote when it has one.
#[derive(Default)]
struct Target {
    slug: String,
    remote: String,
}

fn of_remote(remote: Option<&Remote>) -> Target {
    remote.map_or_else(Target::default, |r| Target { slug: slug_of(&r.url), remote: r.name.clone() })
}

fn with_slug(slug: String, remotes: &[Remote]) -> Target {
    let lower = slug.to_lowercase();
    let remote = remotes.iter().find(|r| slug_of(&r.url).to_lowercase() == lower).map_or_else(String::new, |r| r.name.clone());
    Target { slug, remote }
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

/// The target of a `gh` command with no -R: gh-resolved, else upstream > github > origin.
fn gh_default(dir: &str, env: &Env) -> Target {
    let remotes = remotes(dir, env);
    let resolved = gh_resolved(dir, env);
    if resolved.contains('/') {
        return with_slug(resolved, &remotes);
    }
    let by_name = |name: &str| remotes.iter().find(|r| r.name == name);
    let pick = (!resolved.is_empty())
        .then(|| by_name(&resolved))
        .flatten()
        .or_else(|| GH_REMOTE_RANK.iter().find_map(|name| by_name(name)))
        .or_else(|| remotes.first());
    of_remote(pick)
}

fn push_target(args: &[String], dir: &str, env: &Env) -> Target {
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(t) = words.next() {
        if t.starts_with('-') {
            if PUSH_OPTS_WITH_VALUE.contains(&t.as_str()) {
                words.next();
            }
            continue;
        }
        rest.push(t.as_str());
    }
    let remotes = remotes(dir, env);
    let first = rest.first().copied().unwrap_or("");
    if let Some(named) = remotes.iter().find(|r| r.name == first) {
        return of_remote(Some(named));
    }
    if PUSH_URL.is_match(first) {
        return Target { slug: slug_of(first), remote: String::new() };
    }
    let default = default_remote(dir, env);
    of_remote(remotes.iter().find(|r| r.name == default).or_else(|| remotes.iter().find(|r| r.name == "origin")))
}

fn bare(word: &str) -> &str {
    word.trim_matches(['"', '\''])
}

/// Whether a piece of `command`, cut on every operator whatever the quoting, has git or gh as its command word with a
/// submission word after it, or runs another command whose text names one (KIT-T1655).
pub fn leads_submission(command: &str) -> bool {
    blind_segments(command).iter().any(|segment| {
        let text = segment.text.as_str();
        let words = cleaned(&text.split_whitespace().collect::<Vec<_>>());
        if let Some(at) = command_word_index(&words, &WalkOptions::default()) {
            let submits: Option<&[&str]> = match command_name(bare(&words[at])).to_lowercase().as_str() {
                "git" => Some(&["push"]),
                "gh" => Some(&["create", "comment"]),
                _ => None,
            };
            if let Some(submits) = submits {
                return words[at + 1..].iter().any(|w| submits.contains(&bare(w)));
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
}

/// Every submission of `command`: each segment, then the command strings it runs (`bash -c`, `ssh`, `eval`,
/// substitutions), each from the directory the segments before it reached.
pub fn submissions(command: &str, cwd: &str, env: &Env) -> Vec<Found> {
    let mut out = Vec::new();
    collect(command, cwd, env, &mut out, 0);
    out
}

fn resolve(from: &str, to: &str) -> String {
    jspath::resolve(Style::native(), from, &[to])
}

fn collect(command: &str, cwd: &str, env: &Env, out: &mut Vec<Found>, depth: usize) {
    let mut dir = cwd.to_string();
    for segment in segments(command, "").parts {
        let text = segment.text.trim();
        if text.is_empty() {
            continue;
        }
        let cd = cd_target(text, env);
        if !cd.is_empty() {
            dir = resolve(&dir, &cd);
            continue;
        }
        if depth < MAX_NESTING {
            for run in command_runs(text, "") {
                collect(&run.text, &dir, env, out, depth + 1);
            }
        }
        judge_words(tokenize(text, ""), &dir, env, out);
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
    let name = name.rsplit(['\\', '/']).next().unwrap_or("");
    let bin = EXE.replace(name, "");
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
        let target = if slug.is_empty() { gh_default(dir, env) } else { with_slug(slug, &remotes(dir, env)) };
        out.push(Found { kind, slug: target.slug, remote: target.remote, dir: dir.to_string() });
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
        out.push(Found { kind: PUSH.to_string(), slug: target.slug, remote: target.remote, dir });
    }
}
