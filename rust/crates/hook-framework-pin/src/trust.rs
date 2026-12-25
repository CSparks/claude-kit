//! Whether a project's framework submodule is verifiably the framework (framework-pin/trusted-origin.mjs, KIT-T2246),
//! before its tracked hooks are switched on. The yardstick is the checkout the machine registry records under the
//! framework's name: outside the opened project and listed by the maintainer.

use std::sync::LazyLock;

use hook_file_rules::push_hooks::HOOK_DIRS;
use hook_session_rules::framework_drift::discover::is_submodule_of;
use hook_session_rules::framework_pin::submodule::submodule_path;
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Ending, Program};
use kit_base::Env;
use kit_store::frameworks::frameworks::frameworks_for;
use kit_store::registry::{is_trusted_script_root, read_registry, registry_path, Registry};
use regex::Regex;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static SCHEME_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([A-Za-z][A-Za-z0-9+.-]*://)([^/]*)(.*)$"));
// `[user@]host:path`; a host of two characters or more, so a drive letter stays a path.
static SCP_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([^@/\\:]+@)?([^@/\\:]{2,}):(.*)$"));
const GIT_LIMIT_MS: u64 = 2000;
const FRAMEWORK_MAIN: &str = "refs/remotes/origin/main";
/// Reads only: no lock, no replacement objects, no file-watcher program named by the repository.
const GIT_READ: [&str; 4] = ["--no-optional-locks", "--no-replace-objects", "-c", "core.fsmonitor=false"];

#[derive(Debug, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    /// Everything else matches and only the maintainer's listing is missing.
    Unlisted(String),
    Doubt(String),
}

/// `url` without one trailing slash or `.git`, its host in lower case.
fn normal_origin(url: &str) -> String {
    let bare = url.strip_suffix('/').unwrap_or(url);
    let bare = match bare.strip_suffix(".git") {
        Some(rest) if !rest.is_empty() && !rest.ends_with(['/', '\\']) => rest,
        _ => bare,
    };
    if let Some(full) = SCHEME_URL.captures(bare) {
        let authority = &full[2];
        let host = authority.rfind('@').map_or(0, |at| at + 1);
        return format!("{}{}{}{}", &full[1], &authority[..host], authority[host..].to_lowercase(), &full[3]);
    }
    match SCP_URL.captures(bare) {
        Some(scp) if !scp[3].starts_with("//") => {
            format!("{}{}:{}", scp.get(1).map_or("", |m| m.as_str()), scp[2].to_lowercase(), &scp[3])
        }
        _ => bare.to_string(),
    }
}

/// The command's output, or None when git did not finish with success.
fn read(dir: &str, args: &[&str], env: &Env) -> Option<String> {
    let args = [&GIT_READ[..], args].concat();
    let ran = run_program(&Program { program: "git", args: &args, cwd: dir, env, stdin: None, limit_ms: Some(GIT_LIMIT_MS) });
    matches!(ran.ending, Ending::Exited(Some(0))).then(|| String::from_utf8_lossy(&ran.stdout).into_owned())
}

/// The one origin URL in the repository's own config, "" when it has none, several, or `dir` is no checkout.
fn stored_origin(dir: &str, env: &Env) -> String {
    if !std::path::Path::new(&jspath::join(Style::native(), &[dir, ".git"])).exists() {
        return String::new();
    }
    let out = read(dir, &["config", "--local", "--no-includes", "-z", "--get-all", "remote.origin.url"], env).unwrap_or_default();
    let urls: Vec<&str> = out.split('\0').filter(|u| !u.is_empty()).collect();
    match urls.as_slice() {
        [only] => normal_origin(only),
        _ => String::new(),
    }
}

fn is_within(root: &str, dir: &str) -> Option<bool> {
    let (root, dir) = (jspath::realpath(root)?, jspath::realpath(dir)?);
    let path = jspath::relative(Style::native(), &root, &dir);
    Some(!jspath::is_absolute(Style::native(), &path) && path.split(Style::native().sep()).next() != Some(".."))
}

/// The hooks folders hold exactly what HEAD tracks: nothing staged, edited, added, ignored or hidden from status.
fn hooks_unchanged(sub: &str, env: &Env) -> bool {
    let status = [&["status", "--porcelain", "-z", "--untracked-files=all", "--ignored", "--"][..], &HOOK_DIRS].concat();
    let listing = [&["ls-files", "-v", "-z", "--"][..], &HOOK_DIRS].concat();
    // `ls-files -v` tags a plain tracked entry `H`; any other tag is one whose edits status may not report.
    read(sub, &status, env).is_some_and(|out| out.is_empty())
        && read(sub, &listing, env).is_some_and(|out| out.split('\0').filter(|l| !l.is_empty()).all(|l| l.starts_with("H ")))
}

fn content_doubt(checkout: &str, sub: &str, env: &Env) -> &'static str {
    let head = read(sub, &["rev-parse", "--verify", "HEAD^{commit}"], env).map(|h| h.trim().to_string()).unwrap_or_default();
    if head.is_empty() || read(checkout, &["merge-base", "--is-ancestor", &head, FRAMEWORK_MAIN], env).is_none() {
        return "its HEAD is not on the framework's origin/main";
    }
    if hooks_unchanged(sub, env) { "" } else { "its hooks folder differs from its HEAD" }
}

fn outside_checkout<'a>(root: &str, registry: &'a Registry, name: &str) -> Option<&'a str> {
    registry.project(name).filter(|checkout| is_within(root, checkout) == Some(false))
}

pub fn framework_trust(root: &str, sub_path: &str, frameworks: &str, env: &Env) -> Trust {
    let doubt = |text: &str| Trust::Doubt(text.to_string());
    if !is_submodule_of(root, sub_path) {
        return doubt("it is no real submodule of this project");
    }
    let name = frameworks_for(root, frameworks)
        .into_iter()
        .find(|f| submodule_path(root, f).as_deref() == Some(sub_path))
        .and_then(|f| f.submodule);
    let registry = read_registry(&registry_path(env));
    let Some(checkout) = name.as_deref().and_then(|name| outside_checkout(root, &registry, name)) else {
        return doubt("no framework checkout is registered outside this project");
    };
    let origin = stored_origin(checkout, env);
    let sub = jspath::join(Style::native(), &[root, sub_path]);
    if origin.is_empty() || stored_origin(&sub, env) != origin {
        return doubt("its origin is not the registered framework's");
    }
    let found = content_doubt(checkout, &sub, env);
    if !found.is_empty() {
        return doubt(found);
    }
    if is_trusted_script_root(checkout, &registry) { Trust::Trusted } else { Trust::Unlisted(checkout.to_string()) }
}
