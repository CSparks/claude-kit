//! The repo a submission goes to, read from git's own remotes and config.

use std::sync::LazyLock;

use kit_base::exec::git;
use kit_base::Env;
use regex::Regex;

use crate::policy::pattern;

const GH_REMOTE_RANK: [&str; 3] = ["upstream", "github", "origin"];
const PUSH_OPTS_WITH_VALUE: [&str; 6] = ["-o", "--push-option", "--receive-pack", "--exec", "--repo", "--signed"];

static SLUG: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)^(?:[a-z][a-z0-9+.-]*://)?(?:[^@/\s]+@)?[^/:\s]+[/:](?!\d+/)([^/\s]+)/([^/\s#?]+)")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static PUSH_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^[a-z][a-z0-9+.-]*://|^[^/\\\s]+@[^:\s]+:"));
static GH_RESOLVED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^remote\.(\S+)\.gh-resolved\s+(\S+)"));

/// The repo's slug, and the name of its remote when it has one.
#[derive(Default)]
pub struct Target {
    pub slug: String,
    pub remote: String,
}

struct Remote {
    name: String,
    url: String,
}

/// `owner/repo` from a remote URL (https, ssh, scp spelling) or a github.com web URL, else "".
fn slug_of(url: &str) -> String {
    let url = url.trim().replace('\\', "/");
    let Ok(Some(found)) = SLUG.captures(&url) else { return String::new() };
    let (Some(owner), Some(repo)) = (found.get(1), found.get(2)) else { return String::new() };
    let repo = repo.as_str();
    let cut = repo.len().saturating_sub(".git".len());
    let repo = if repo.to_ascii_lowercase().ends_with(".git") { &repo[..cut] } else { repo };
    format!("{}/{repo}", owner.as_str())
}

fn remotes(dir: &str, env: &Env) -> Vec<Remote> {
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

fn of_remote(remote: Option<&Remote>) -> Target {
    remote.map_or_else(Target::default, |r| Target { slug: slug_of(&r.url), remote: r.name.clone() })
}

fn matched(slug: String, remotes: &[Remote]) -> Target {
    let lower = slug.to_lowercase();
    let remote = remotes.iter().find(|r| slug_of(&r.url).to_lowercase() == lower).map_or_else(String::new, |r| r.name.clone());
    Target { slug, remote }
}

/// A repo a `gh` command names, with its remote in `dir`.
pub fn named(slug: String, dir: &str, env: &Env) -> Target {
    matched(slug, &remotes(dir, env))
}

/// The target of a `gh` command that names none: gh-resolved, else upstream > github > origin.
pub fn gh_default(dir: &str, env: &Env) -> Target {
    let remotes = remotes(dir, env);
    let resolved = gh_resolved(dir, env);
    if resolved.contains('/') {
        return matched(resolved, &remotes);
    }
    let by_name = |name: &str| remotes.iter().find(|r| r.name == name);
    let pick = (!resolved.is_empty())
        .then(|| by_name(&resolved))
        .flatten()
        .or_else(|| GH_REMOTE_RANK.iter().find_map(|name| by_name(name)))
        .or_else(|| remotes.first());
    of_remote(pick)
}

/// Where the `git push` with these arguments goes.
pub fn push_target(args: &[String], dir: &str, env: &Env) -> Target {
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
