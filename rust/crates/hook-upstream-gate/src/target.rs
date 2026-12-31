//! The repo a submission goes to, read from git's own remotes and config. A git that does not answer is remembered, so
//! the gate refuses what it could not check.

use std::sync::LazyLock;

use kit_base::local_path::leads_away;
use kit_base::runner::{run_program, Ending, Program};
use kit_base::{local_files, Env};
use regex::Regex;

use crate::policy::{is_own_slug, pattern};

const GH_REMOTE_RANK: [&str; 3] = ["upstream", "github", "origin"];
const PUSH_OPTS_WITH_VALUE: [&str; 4] = ["-o", "--push-option", "--receive-pack", "--exec"];
/// The settings that say where a bare push goes, section and name in lower case as git prints them.
const DEFAULT_REMOTE_KEYS: &str = r"^(remote\.pushdefault|branch\..*\.(pushremote|remote))$";
/// Names the repository when no word of the line does.
const REPO_OPT: &str = "--repo";
/// One slow git fits in the gate's own 15 s with time to say so; past those the gate refuses at its limit.
const GIT_LIMIT_MS: u64 = 10_000;
const UNSET: i32 = 1;
const NO_REPOSITORY: &str = "not a git repository";

static SLUG: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)^(?:[a-z][a-z0-9+.-]*://)?(?:[^@/\s]+@)?[^/:\s]+[/:](?!\d+/)([^/\s]+)/([^/\s#?]+)")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static PUSH_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^[a-z][a-z0-9+.-]*://|^[^/\\\s]+@[^:\s]+:"));
static GH_RESOLVED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^remote\.(\S+)\.gh-resolved\s+(\S+)"));

/// Git in `dir`: what it printed, "" where there is nothing to say (no repository, an unset key, no such folder), and
/// why not where it did not answer.
pub fn read_git(args: &[&str], dir: &str, env: &Env) -> Result<String, String> {
    read_git_within(args, dir, env, GIT_LIMIT_MS)
}

fn read_git_within(args: &[&str], dir: &str, env: &Env, limit_ms: u64) -> Result<String, String> {
    if leads_away(dir) {
        return Err(format!("{dir} goes through a link that leads to another machine"));
    }
    if !local_files::is_dir(dir) {
        return Ok(String::new());
    }
    let mut env = env.clone();
    env.set("GIT_OPTIONAL_LOCKS", "0");
    let ran = run_program(&Program { program: "git", args, cwd: dir, env: &env, stdin: None, limit_ms: Some(limit_ms) });
    let said = String::from_utf8_lossy(&ran.stderr);
    match ran.ending {
        Ending::Exited(Some(0)) => Ok(String::from_utf8_lossy(&ran.stdout).into_owned()),
        Ending::Exited(Some(UNSET)) if args.first() == Some(&"config") => Ok(String::new()),
        Ending::Exited(_) if said.contains(NO_REPOSITORY) => Ok(String::new()),
        Ending::Exited(_) => Err(format!("git {} failed: {}", args.join(" "), said.trim().lines().next().unwrap_or(""))),
        Ending::TimedOut => Err(format!(
            "git was slow: `git {}` gave no answer in {limit_ms} ms, as on a loaded machine. Nothing is wrong with the command: run it again.",
            args.join(" ")
        )),
        Ending::NotStarted(kind) => Err(format!("git could not be started: {}", std::io::Error::from(kind))),
    }
}

/// The repo's slug, the name of its remote when it has one, and the first git failure met on the way.
#[derive(Default)]
pub struct Target {
    pub slug: String,
    pub remote: String,
    pub unchecked: Option<String>,
}

struct Remote {
    name: String,
    /// The fetch address.
    url: String,
    /// Where a push goes: the push addresses, which `pushurl` may set apart from the fetch address.
    push: Vec<String>,
}

struct Repo<'a> {
    dir: &'a str,
    env: &'a Env,
    failed: Option<String>,
}

impl Repo<'_> {
    fn git(&mut self, args: &[&str]) -> String {
        read_git(args, self.dir, self.env).unwrap_or_else(|why| {
            self.failed.get_or_insert(why);
            String::new()
        })
    }

    fn remotes(&mut self) -> Vec<Remote> {
        let mut seen: Vec<Remote> = Vec::new();
        for line in self.git(&["remote", "-v"]).split('\n') {
            let Some((name, rest)) = line.split_once('\t') else { continue };
            let Some((url, pushes)) = rest.rsplit_once(" (push)").map(|(url, _)| (url, true)).or_else(|| rest.rsplit_once(" (fetch)").map(|(url, _)| (url, false)))
            else {
                continue;
            };
            let at = seen.iter().position(|r| r.name == name).unwrap_or_else(|| {
                seen.push(Remote { name: name.to_string(), url: url.to_string(), push: Vec::new() });
                seen.len() - 1
            });
            if pushes {
                seen[at].push.push(url.to_string());
            }
        }
        seen
    }

    /// Where a bare `git push` goes, "" when nothing says.
    fn default_remote(&mut self) -> String {
        let branch = self.git(&["branch", "--show-current"]).trim().to_string();
        let set = self.git(&["config", "-z", "--get-regexp", DEFAULT_REMOTE_KEYS]);
        // Of a key set twice the last one counts, as for git.
        let config = |key: &str| {
            let values = set.split('\0').filter_map(|entry| entry.split_once('\n')).filter(|(name, _)| *name == key);
            values.last().map_or(String::new(), |(_, value)| value.trim().to_string())
        };
        let of_branch = |name: &str| if branch.is_empty() { String::new() } else { config(&format!("branch.{branch}.{name}")) };
        let ranked = [of_branch("pushremote"), config("remote.pushdefault"), of_branch("remote")];
        ranked.into_iter().find(|found| !found.is_empty()).unwrap_or_default()
    }

    /// The `gh repo set-default` choice: `owner/repo`, a remote's name, or "".
    fn gh_resolved(&mut self) -> String {
        let out = self.git(&["config", "--get-regexp", r"^remote\..*\.gh-resolved$"]);
        GH_RESOLVED
            .captures(out.split('\n').next().unwrap_or(""))
            .map_or_else(String::new, |m| if &m[2] == "base" { m[1].to_string() } else { m[2].to_string() })
    }

    fn done(self, (slug, remote): (String, String)) -> Target {
        Target { slug, remote, unchecked: self.failed }
    }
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

fn of_remote(remote: Option<&Remote>) -> (String, String) {
    remote.map_or_else(Default::default, |r| (slug_of(&r.url), r.name.clone()))
}

/// What a push to the remote reaches: of its addresses the first that is someone else's, else the first.
fn of_push(remote: Option<&Remote>, env: &Env) -> (String, String) {
    remote.map_or_else(Default::default, |r| {
        let slugs: Vec<String> = r.push.iter().map(|url| slug_of(url)).collect();
        let foreign = slugs.iter().find(|slug| !slug.is_empty() && !is_own_slug(slug, env));
        let slug = foreign.or_else(|| slugs.first()).cloned().unwrap_or_else(|| slug_of(&r.url));
        (slug, r.name.clone())
    })
}

fn matched(slug: String, remotes: &[Remote]) -> (String, String) {
    let lower = slug.to_lowercase();
    let points_there = |r: &&Remote| std::iter::once(&r.url).chain(&r.push).any(|url| slug_of(url).to_lowercase() == lower);
    let remote = remotes.iter().find(points_there).map_or_else(String::new, |r| r.name.clone());
    (slug, remote)
}

/// A repo a `gh` command names, with its remote in `dir`.
pub fn named(slug: String, dir: &str, env: &Env) -> Target {
    let mut repo = Repo { dir, env, failed: None };
    let found = matched(slug, &repo.remotes());
    repo.done(found)
}

/// The target of a `gh` command that names none: gh-resolved, else upstream > github > origin.
pub fn gh_default(dir: &str, env: &Env) -> Target {
    let mut repo = Repo { dir, env, failed: None };
    let remotes = repo.remotes();
    let resolved = repo.gh_resolved();
    if resolved.contains('/') {
        let found = matched(resolved, &remotes);
        return repo.done(found);
    }
    let by_name = |name: &str| remotes.iter().find(|r| r.name == name);
    let pick = (!resolved.is_empty())
        .then(|| by_name(&resolved))
        .flatten()
        .or_else(|| GH_REMOTE_RANK.iter().find_map(|name| by_name(name)))
        .or_else(|| remotes.first());
    repo.done(of_remote(pick))
}

/// Where the `git push` with these arguments goes. A URL is matched to the remote of its repo.
pub fn push_target(args: &[String], dir: &str, env: &Env) -> Target {
    let mut rest = Vec::new();
    let mut words = args.iter();
    let mut repo_option = None;
    while let Some(t) = words.next() {
        if t == REPO_OPT {
            repo_option = words.next().map(String::as_str);
        } else if let Some(value) = t.strip_prefix(REPO_OPT).and_then(|rest| rest.strip_prefix('=')) {
            repo_option = Some(value);
        } else if t.starts_with('-') {
            if PUSH_OPTS_WITH_VALUE.contains(&t.as_str()) {
                words.next();
            }
        } else {
            rest.push(t.as_str());
        }
    }
    let mut repo = Repo { dir, env, failed: None };
    let remotes = repo.remotes();
    let first = rest.first().copied().or(repo_option).unwrap_or("");
    if let Some(named) = remotes.iter().find(|r| r.name == first) {
        return repo.done(of_push(Some(named), env));
    }
    if PUSH_URL.is_match(first) {
        let found = matched(slug_of(first), &remotes);
        return repo.done(found);
    }
    // The config may name an address in place of a remote, as `gh pr checkout` does for a contributor's fork.
    let default = repo.default_remote();
    if PUSH_URL.is_match(&default) {
        let found = matched(slug_of(&default), &remotes);
        return repo.done(found);
    }
    let found = of_push(remotes.iter().find(|r| r.name == default).or_else(|| remotes.iter().find(|r| r.name == "origin")), env);
    repo.done(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_git_past_its_time_is_said_to_be_slow_and_worth_another_try() {
        let dir = std::env::temp_dir();
        let why = read_git_within(&["--version"], &dir.to_string_lossy(), &Env::from_process(), 0).expect_err("no time at all");
        assert!(why.contains("git was slow") && why.contains("run it again"), "{why}");
    }
}
