//! A link that fails on an undefined `anon.<hash>.llvm` symbol comes from a half-written incremental unit. Its crate's units
//! are cleared, once no other build uses the target folder, and the command runs once more.

use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::build_slot_store::{live_holds, UNREADABLE};
use kit_build::machine::now_ms;
use regex::Regex;
use serde_json::Value;

use crate::record::join;

const BUSY_FOR: Duration = Duration::from_secs(60);
const LOOK_EVERY: Duration = Duration::from_secs(2);
const FAILED: &str = "link failure (undefined anon.*.llvm symbol)";

fn fixed(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

static LINK_FAILED: LazyLock<Regex> = LazyLock::new(|| fixed(r"linking with `[^`]+` failed"));
static UNDEFINED: LazyLock<Regex> = LazyLock::new(|| fixed(r"undefined symbol: anon\.[0-9a-f]+\.\d+\.llvm\."));
static NOT_COMPILED: LazyLock<Regex> = LazyLock::new(|| fixed(r"could not compile `([^`]+)`"));
static LINKED_CRATE: LazyLock<Regex> = LazyLock::new(|| fixed(r">>>\s+lib(\w+)-[0-9a-f]{16}\.rlib\("));
static LINKER_OUT: LazyLock<Regex> = LazyLock::new(|| fixed(r"/OUT:(.+?)[\\/]+(?:debug|release)[\\/]+deps[\\/]"));
static DRIVE_PATH: LazyLock<Regex> = LazyLock::new(|| fixed(r#"^[A-Za-z]:[\\/][^<>:"|?*\x00]*$"#));

fn is_crate_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The crates whose units may be stale: those the linker names, then the one that did not compile. `None` when the output
/// shows no such failure, or a name no crate has.
fn failure(log: &str) -> Option<Vec<String>> {
    if !LINK_FAILED.is_match(log) || !UNDEFINED.is_match(log) {
        return None;
    }
    let mut crates: Vec<String> = Vec::new();
    for name in LINKED_CRATE.captures_iter(log).map(|found| found[1].to_string()).filter(|name| is_crate_name(name)) {
        if !crates.contains(&name) {
            crates.push(name);
        }
    }
    if let Some(found) = NOT_COMPILED.captures(log) {
        if !is_crate_name(&found[1]) {
            return None;
        }
        crates.push(found[1].to_string());
    }
    Some(crates)
}

fn comparable(path: &str) -> String {
    let slashed = path.replace('\\', "/").trim_end_matches('/').to_string();
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

fn is_inside(path: &str, folder: &str) -> bool {
    let (path, folder) = (comparable(path), comparable(folder));
    path == folder || path.starts_with(&format!("{folder}/"))
}

/// The path the output names, as the one value that is judged and used: absolute, on a drive, with no share or device.
fn named_path(raw: &str) -> Option<String> {
    let text = raw.replace("\\\\", "\\");
    let is_plain = if cfg!(windows) { DRIVE_PATH.is_match(&text) } else { text.starts_with('/') && !text.starts_with("//") && !text.contains('\0') };
    is_plain.then(|| jspath::resolve(Style::native(), &text, &[]))
}

/// The target folder of the failed build. The output is untrusted text: what it names is taken only when it is the
/// configured folder or lies in the checkout, by its text and again with its links followed.
fn target_of(log: &str, cwd: &str, root: &str, env: &Env) -> Option<String> {
    let resolve = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    let configured = env.non_empty("CARGO_TARGET_DIR").map(resolve);
    let configured_real = configured.as_deref().and_then(jspath::realpath);
    let roots: Vec<String> = [Some(resolve(root)), jspath::realpath(root)].into_iter().flatten().collect();
    let is_allowed = |dir: &str| {
        let is_configured = [&configured, &configured_real].into_iter().flatten().any(|one| comparable(one) == comparable(dir));
        is_configured || roots.iter().any(|root| is_inside(dir, root))
    };
    let accepted = |dir: String| Some(dir).filter(|dir| is_allowed(dir)).and_then(|dir| jspath::realpath(&dir)).filter(|real| is_allowed(real));
    let named = LINKER_OUT.captures(log).and_then(|found| named_path(&found[1])).and_then(accepted);
    named.or(configured_real.clone()).or_else(|| accepted(join(&[cwd, "target"])))
}

/// Removes the incremental units of `crates`, of every crate when none is named, and counts them.
fn clear(target: &str, crates: &[String]) -> usize {
    let plain = |name: &str| name.replace('-', "_");
    let wanted: Vec<String> = crates.iter().map(|name| plain(name)).collect();
    let folders = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let units = folders(Path::new(target)).flat_map(|profile| folders(&profile.path().join("incremental")));
    let is_stale = |unit: &std::fs::DirEntry| {
        let name = unit.file_name().to_string_lossy().into_owned();
        wanted.is_empty() || wanted.contains(&plain(name.rsplit_once('-').map_or(&name, |(owner, _)| owner)))
    };
    units.filter(is_stale).filter(|unit| std::fs::remove_dir_all(unit.path()).is_ok()).count()
}

/// The other builds that use the checkout of `target`.
fn builds_in(target: &str, env: &Env) -> Vec<String> {
    let checkout = jspath::dirname(Style::native(), target);
    let holds = live_holds(&slot_dir(env), now_ms()).unwrap_or_default();
    let text = |hold: &Value, key: &str| hold.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let named = |hold: &Value| {
        if hold.get(UNREADABLE).is_some() {
            return Some(format!("a hold record still being written ({})", text(hold, "name")));
        }
        let (cwd, label) = (text(hold, "cwd"), text(hold, "label"));
        let shares = !cwd.is_empty() && (is_inside(&cwd, &checkout) || is_inside(&checkout, &cwd));
        shares.then(|| format!("pid {} {}", hold["pid"], if label.is_empty() { "a cargo build" } else { &label }))
    };
    holds.iter().filter_map(named).collect()
}

/// What was done about a stale link.
pub struct Recovered {
    pub note: String,
    /// The units are cleared, so the command is worth another run.
    pub retries: bool,
}

/// `None` when the output shows no stale link, or the run was stopped meanwhile. `goes_on` is asked while another build
/// uses the folder.
pub fn recover(log: &str, cwd: &str, root: &str, env: &Env, mut goes_on: impl FnMut(Duration) -> bool) -> Option<Recovered> {
    let crates = failure(log)?;
    let said = |note: String| Some(Recovered { note, retries: false });
    let Some(target) = target_of(log, cwd, root, env) else {
        return said(format!("{FAILED}: the target folder is not known, so nothing was cleared and the command was not retried"));
    };
    let began = Instant::now();
    let mut busy = builds_in(&target, env);
    while !busy.is_empty() && began.elapsed() < BUSY_FOR {
        if !goes_on(LOOK_EVERY) {
            return None;
        }
        busy = builds_in(&target, env);
    }
    if let Some(first) = busy.first() {
        return said(format!("{FAILED}: not cleared, {} other build(s) hold {target} ({first}); not retried", busy.len()));
    }
    let removed = clear(&target, &crates);
    let of = if crates.is_empty() { "all crates".to_string() } else { crates.join(", ") };
    Some(Recovered { note: format!("{FAILED}: cleared {removed} incremental unit(s) of {of} and retried once"), retries: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    const FAILURE: &str = "error: linking with `rust-lld.exe` failed: exit code: 1\nrust-lld: error: undefined symbol: anon.0a1b.7.llvm.99\n>>> librg_core-0123456789abcdef.rlib(x)\nerror: could not compile `the-game` (bin)";

    fn slots(folder: &Folder) -> Env {
        Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", join(&[&folder.0, "slots"]).as_str())])
    }

    #[test]
    fn the_units_of_the_crates_the_linker_names_are_cleared() {
        let folder = Folder::new("link");
        let unit = |name: &str| join(&[&folder.0, "target", "debug", "incremental", name]);
        let units = ["rg_core-1abc", "the_game-2abc", "other-3abc"].map(unit);
        units.iter().for_each(|unit| std::fs::create_dir_all(unit).unwrap());
        let found = recover(FAILURE, &folder.0, &folder.0, &slots(&folder), |_| panic!("no other build runs")).expect("a stale link");
        assert!(found.retries && found.note.contains("cleared 2 incremental unit(s) of rg_core, the-game"), "{}", found.note);
        assert_eq!(units.map(|unit| Path::new(&unit).exists()), [false, false, true]);
        assert!(recover("error: could not compile `a`", &folder.0, &folder.0, &slots(&folder), |_| true).is_none());
    }

    #[test]
    fn a_folder_outside_the_checkout_is_not_touched() {
        let folder = Folder::new("link-out");
        let elsewhere = Folder::new("link-elsewhere");
        let unit = join(&[&elsewhere.0, "debug", "incremental", "rg_core-1abc"]);
        std::fs::create_dir_all(&unit).unwrap();
        let log = format!("{FAILURE}\n/OUT:{}\\debug\\deps\\x.exe", elsewhere.0);
        let found = recover(&log, &folder.0, &folder.0, &slots(&folder), |_| true).expect("a stale link");
        assert!(!found.retries && found.note.contains("not known"), "{}", found.note);
        assert!(Path::new(&unit).exists());
        let mut env = slots(&folder);
        env.set("CARGO_TARGET_DIR", &elsewhere.0);
        assert!(recover(&log, &folder.0, &folder.0, &env, |_| true).expect("a stale link").retries && !Path::new(&unit).exists(), "the configured one is");
    }
}
