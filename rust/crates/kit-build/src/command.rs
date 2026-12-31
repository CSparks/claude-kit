//! What a cargo command line does and how many cores it names (scripts/broker/build-classify.mjs, jobs-flags.mjs,
//! cargo-config-jobs.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_broker::alias::alias_of;
use regex::Regex;

const VALUE_FLAGS: [&str; 5] = ["--config", "-Z", "-C", "--color", "--manifest-path"];
/// What asks only for help or a version, as a flag and as a subcommand.
const INFO_FLAGS: [&str; 4] = ["--version", "-V", "--help", "-h"];
const INFO_WORDS: [&str; 2] = ["help", "version"];
const SHORT_NAMES: [(&str, &str); 5] = [("b", "build"), ("c", "check"), ("t", "test"), ("r", "run"), ("d", "doc")];
const COMPILING: [&str; 14] = ["test", "build", "check", "clippy", "bench", "nextest", "run", "ndk", "doc", "install", "fix", "rustc", "rustdoc", "miri"];
const TESTING: [&str; 3] = ["test", "bench", "run"];
/// What compiles the sources as every other build does. A lint that denies, a flag given to `rustc` or a fault in a doc comment
/// fails the others and no build.
const PLAIN: [&str; 4] = ["build", "check", "run", "test"];
/// The tools that start cargo themselves, each its own subcommand; they compile whatever they are asked.
const NEXTEST: &str = "cargo-nextest";
pub const CARGO: &str = "cargo";
pub const TOOLS: [&str; 3] = [CARGO, NEXTEST, "cargo-ndk"];
const MAX_ALIAS_DEPTH: usize = 5;

static ATTACHED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(--jobs=|--build-jobs=|--test-threads=|-j)([0-9]+)$").expect("fixed pattern"));
static JOBS_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*jobs\s*=\s*([0-9]+)").expect("fixed pattern"));
static QUIET_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bquiet\s*=\s*true").expect("fixed pattern"));
static SECTION:LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[([^\]]+)\]").expect("fixed pattern"));

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// The subcommand with its aliases resolved, empty when there is none.
    pub sub: String,
    /// The subcommand of cargo the command line names, its short name written out; empty for a project's alias.
    pub named: String,
    /// It compiles, so it takes cores from the budget.
    pub compiles: bool,
    /// It starts the built program.
    pub runs: bool,
    /// It has a run phase after compiling.
    pub tests: bool,
}

impl Judged {
    /// Whether another build of the same sources would fail as this one does.
    pub fn speaks_for_others(&self) -> bool {
        PLAIN.contains(&self.sub.as_str())
    }
}

pub(crate) fn subcommand(args: &[String]) -> &str {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if VALUE_FLAGS.contains(&arg.as_str()) {
            rest.next();
        } else if !arg.starts_with(['+', '-']) {
            return arg;
        }
    }
    ""
}

/// What cargo's short name `name` stands for.
fn long_name(name: &str) -> Option<&'static str> {
    SHORT_NAMES.iter().find(|(short, _)| *short == name).map(|(_, long)| *long)
}

/// The subcommand `typed` of cargo itself; empty for a project's alias and when its aliases cannot be read.
fn named(typed: &str, cwd: &str) -> String {
    let is_cargos = matches!(alias_of(&format!("cargo {typed}"), cwd), Ok(None));
    if is_cargos { long_name(typed).unwrap_or(typed).to_string() } else { String::new() }
}

fn expanded(sub: &str, cwd: &str) -> String {
    let mut name = sub.to_string();
    for _ in 0..MAX_ALIAS_DEPTH {
        let next = match alias_of(&format!("cargo {name}"), cwd) {
            Ok(Some(alias)) => subcommand(&alias).to_string(),
            _ => long_name(&name).unwrap_or_default().to_string(),
        };
        if next.is_empty() || next == name {
            break;
        }
        name = next;
    }
    name
}

/// Whether the line asks only for help or a version: by a flag ahead of a bare `--` that is no option's value, or by `help` or
/// `version` as the subcommand. `cargo install` takes `--version` with a value and compiles.
fn only_tells(tool: &str, args: &[String], cwd: &str) -> bool {
    let own = &args[..args.iter().position(|arg| arg == "--").unwrap_or(args.len())];
    // A tool cargo starts is given its own name first.
    let typed = match tool.strip_prefix("cargo-") {
        Some(name) => own.iter().map(String::as_str).find(|word| *word != name).unwrap_or_default(),
        None => subcommand(own),
    };
    let installs = tool == CARGO && expanded(typed, cwd) == "install";
    let is_value = |at: usize| at > 0 && VALUE_FLAGS.contains(&own[at - 1].as_str());
    let names_a_release = |at: usize| installs && own[at] == "--version" && own[..at].iter().any(|word| word == typed);
    let by_flag = own.iter().enumerate().any(|(at, arg)| INFO_FLAGS.contains(&arg.as_str()) && !is_value(at) && !names_a_release(at));
    by_flag || INFO_WORDS.contains(&typed)
}

/// What `<tool> <args>` does in `cwd`.
pub fn judge(tool: &str, args: &[String], cwd: &str) -> Judged {
    if only_tells(tool, args, cwd) {
        return Judged::default();
    }
    if tool != CARGO {
        return Judged { sub: tool.to_string(), named: tool.to_string(), compiles: true, runs: false, tests: tool == NEXTEST };
    }
    let sub = expanded(subcommand(args), cwd);
    let is = |list: &[&str]| list.contains(&sub.as_str());
    Judged { compiles: is(&COMPILING), runs: sub == "run", tests: is(&TESTING), named: named(subcommand(args), cwd), sub }
}

/// Whether cargo may keep its own lines to itself: a flag, a variable or a config file says so. A config given as a file on the
/// command line is not read and counts as quiet, as does a project's own alias, which may hold any flag.
pub fn is_quiet(args: &[String], cwd: &str, env: &Env) -> bool {
    if !matches!(alias_of(&format!("cargo {}", subcommand(args)), cwd), Ok(None)) {
        return true;
    }
    let own = &args[..args.iter().position(|arg| arg == "--").unwrap_or(args.len())];
    let set = |value: &str| value.contains("quiet") || !value.contains('=');
    let by_flag = own.iter().enumerate().any(|(at, arg)| {
        let short = arg.starts_with('-') && !arg.starts_with("--") && arg.contains('q');
        short || arg == "--quiet" || arg.strip_prefix("--config=").is_some_and(set) || (at > 0 && own[at - 1] == "--config" && set(arg))
    });
    let by_env = env.get("CARGO_TERM_QUIET").is_some_and(|value| !["", "false"].contains(&value));
    let home = env.non_empty("CARGO_HOME").map_or_else(|| jspath::join(Style::native(), &[&env.home_dir(), ".cargo"]), str::to_string);
    let folders = folders_above(cwd).into_iter().map(|dir| jspath::join(Style::native(), &[&dir, ".cargo"])).chain([home]);
    by_flag || by_env || folders.flat_map(|dir| config_files(&dir)).any(|file| std::fs::read(file).is_ok_and(|text| QUIET_LINE.is_match(&String::from_utf8_lossy(&text))))
}

/// `args` with every core count ahead of a bare `--` replaced by what `change` makes of it.
fn each_count(args: &[String], mut change: impl FnMut(i64) -> i64) -> Vec<String> {
    let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    let mut out = args.to_vec();
    for i in 0..end {
        if let Some((prefix, count)) = ATTACHED.captures(&args[i]).and_then(|c| Some((c[1].to_string(), c[2].parse().ok()?))) {
            out[i] = format!("{prefix}{}", change(count));
        } else if i > 0 && ["-j", "--jobs", "--build-jobs", "--test-threads"].contains(&args[i - 1].as_str()) {
            if let Some(count) = args[i].parse().ok().filter(|_| args[i].bytes().all(|b| b.is_ascii_digit())) {
                out[i] = change(count).to_string();
            }
        }
    }
    out
}

/// The largest core count the command line names.
pub fn requested_jobs(args: &[String]) -> Option<i64> {
    let mut largest = None;
    each_count(args, |count| {
        largest = largest.max(Some(count));
        count
    });
    largest
}

/// The command line without its compile job counts.
pub fn without_jobs(args: &[String]) -> Vec<String> {
    let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let takes = |at: usize| ["-j", "--jobs"].contains(&args[at].as_str()) && args.get(at + 1).is_some_and(|next| is_number(next));
    let attached = |arg: &str| arg.strip_prefix("--jobs=").or_else(|| arg.strip_prefix("-j")).is_some_and(is_number);
    let dropped = |at: usize| at < end && (takes(at) || attached(&args[at]) || (at > 0 && takes(at - 1)));
    args.iter().enumerate().filter(|(at, _)| !dropped(*at)).map(|(_, arg)| arg.clone()).collect()
}

/// The command line with no core count above `cores`.
pub fn clamp_jobs(args: &[String], cores: i64) -> Vec<String> {
    each_count(args, |count| count.min(cores))
}

fn jobs_in(file: &str) -> Option<i64> {
    let text = std::fs::read(file).ok()?;
    let mut in_build = false;
    for line in String::from_utf8_lossy(&text).lines() {
        if let Some(section) = SECTION.captures(line) {
            in_build = section[1].trim() == "build";
        } else if let Some(jobs) = JOBS_LINE.captures(line).filter(|_| in_build) {
            return jobs[1].parse().ok();
        }
    }
    None
}

/// `cwd` and every folder above it.
pub fn folders_above(cwd: &str) -> Vec<String> {
    let mut found = vec![jspath::resolve(Style::native(), cwd, &[])];
    loop {
        let last = &found[found.len() - 1];
        let up = jspath::dirname(Style::native(), last);
        if up == *last {
            return found;
        }
        found.push(up);
    }
}

/// The files cargo reads settings from in `folder`.
pub fn config_files(folder: &str) -> [String; 2] {
    ["config.toml", "config"].map(|name| jspath::join(Style::native(), &[folder, name]))
}

/// The `[build] jobs` cargo would use in `cwd`.
pub fn config_jobs(cwd: &str) -> Option<i64> {
    let files = folders_above(cwd).into_iter().flat_map(|dir| config_files(&jspath::join(Style::native(), &[&dir, ".cargo"])));
    files.filter(|file| Path::new(file).exists()).find_map(|file| jobs_in(&file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn a_command_is_judged_by_what_it_ends_up_running() {
        let judged = |line: &str| judge(CARGO, &words(line), "D:/no-such-folder");
        assert_eq!(judged("test -p x"), Judged { sub: "test".into(), named: "test".into(), compiles: true, runs: false, tests: true });
        assert!(judged("r").runs && judged("+nightly check").compiles && !judged("check").tests);
        assert!(!judged("fmt").compiles && !judged("--version").compiles && !judged("build --help").compiles);
        assert!(judged("--color always b").speaks_for_others());
        for line in ["clippy", "rustc --lib -- --cfg wip", "doc", "nextest run"] {
            assert!(judged(line).compiles && !judged(line).speaks_for_others(), "{line}");
        }
        assert!(!judged("clean").compiles);
        for line in ["run -- --help", "run --bin x -- -V", "test -- -h", "test version", "t help", "build -p help", "run --bin version", "install --version 1.2.0 x"] {
            assert!(judged(line).compiles, "{line}");
        }
        for line in ["build --help", "test -h -- x", "--version", "-V", "help build", "+nightly help", "--color always version", "install --help", "--version install x"] {
            assert!(!judged(line).compiles, "{line}");
        }
    }

    #[test]
    fn a_tool_that_starts_cargo_compiles_whatever_it_is_asked() {
        let judged = |tool: &str, line: &str| judge(tool, &words(line), "D:/no-such-folder");
        assert_eq!(judged(NEXTEST, "nextest run"), Judged { sub: NEXTEST.into(), named: NEXTEST.into(), compiles: true, runs: false, tests: true });
        assert!(judged("cargo-ndk", "ndk -t arm64-v8a build").compiles && !judged("cargo-ndk", "ndk build").tests && !judged("cargo-ndk", "--version").compiles);
        for (tool, line) in [(NEXTEST, "nextest run version"), (NEXTEST, "nextest run -p help"), (NEXTEST, "nextest run -- --version"), ("cargo-ndk", "ndk -t arm64-v8a build -p help")] {
            assert!(judged(tool, line).compiles, "{tool} {line}");
        }
        for (tool, line) in [(NEXTEST, "nextest --version"), (NEXTEST, "nextest help run"), (NEXTEST, "nextest run --help"), (NEXTEST, "help"), ("cargo-ndk", "ndk --version"), ("cargo-ndk", "ndk help")] {
            assert!(!judged(tool, line).compiles, "{tool} {line}");
        }
    }

    #[test]
    fn a_quiet_cargo_is_known_by_its_flags_and_its_variable() {
        let quiet = |line: &str, value: &str| is_quiet(&words(line), "D:/no-such-folder", &Env::from_pairs([("CARGO_TERM_QUIET", value), ("CARGO_HOME", "D:/no-such-home")]));
        for line in ["run -q", "test --quiet", "run -vq", "run --config term.quiet=true", "run --config=term.quiet=true", "run --config my.toml"] {
            assert!(quiet(line, ""), "{line}");
        }
        assert!(quiet("run", "true") && !quiet("run", "false"));
        assert!(!quiet("test -p quiet --config a=1 -- -q --quiet", ""));
    }

    #[test]
    fn core_counts_are_read_and_cut_ahead_of_the_programs_own_arguments() {
        assert_eq!(requested_jobs(&words("test -j 15 --jobs=20 -- --test-threads=32")), Some(20));
        assert_eq!(requested_jobs(&words("test -p x -- -j 9")), None);
        assert_eq!(clamp_jobs(&words("test -j 24 --jobs=30 -j3 -p x -- -j 99"), 14), words("test -j 14 --jobs=14 -j3 -p x -- -j 99"));
    }
}
