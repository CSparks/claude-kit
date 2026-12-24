//! Which `install` words of one command a known non-copying command positively owns.
//!
//! Owners, each in exact forms (any other form owns nothing): a package manager whose own subcommand is `install`; `make`,
//! `gmake` and `ninja` with `install` a target word; `meson install`; `cmake --build DIR --target install`; git, whose words
//! are text; `python -m pip|pipx|uv ... install`. The owner is the command a strict walk finds past wrappers.

use std::sync::LazyLock;

use regex::Regex;

use crate::command_lead::{command_name, command_word_index, lead_index, Operands, WalkOptions};
use crate::js;

const PYTHON_FLAGS: &[&str] = &["-I", "-u", "-B", "-s", "-S", "-E", "-q", "-O", "-OO"];
const PYTHON_MODULES: &[&str] = &["pip", "pip3", "pipx", "uv"];
const SHARED_FLAGS: &[&str] = &[
    "-y", "--yes", "-q", "--quiet", "-v", "--verbose", "--silent", "-g", "--global", "--no-audit", "--no-fund", "--force",
    "--dry-run", "--locked", "--frozen", "--offline", "--user",
];
const WRAPPERS: &[&str] = &["busybox", "wsl", "fakeroot", "chroot", "strace", "flock", "nsenter", "taskset", "parallel"];
const OPERANDS: &[Operands] = &[
    Operands { name: "chroot", count: 1, flag_replaces: false },
    Operands { name: "flock", count: 1, flag_replaces: false },
    Operands { name: "taskset", count: 1, flag_replaces: true },
];
const NO_SUBCOMMAND: &[&[&str]] = &[&[]];

/// The options that take a value, and the subcommand words that may stand before `install`.
struct Manager {
    values: &'static [&'static str],
    paths: &'static [&'static [&'static str]],
}

const fn takes(values: &'static [&'static str]) -> Manager {
    Manager { values, paths: NO_SUBCOMMAND }
}

const PIP: &[&str] = &["--cache-dir", "--log", "--proxy", "--retries", "--timeout", "--cert", "--client-cert"];
const APT: &[&str] = &["-o", "-c", "-t", "--target-release"];
const DNF: &[&str] = &["-c", "--config", "--installroot", "--releasever", "--setopt", "--enablerepo", "--disablerepo", "-x", "--exclude"];

fn manager(name: &str) -> Option<Manager> {
    Some(match name {
        "npm" => takes(&["--prefix", "--workspace", "-w", "--registry", "--cache", "--userconfig"]),
        "pnpm" => takes(&["--dir", "-C", "--filter", "-F", "--registry"]),
        "yarn" => takes(&["--cwd", "--registry", "--cache-folder"]),
        "bun" => takes(&["--cwd", "--registry", "--cache-dir"]),
        "cargo" => takes(&["--manifest-path", "--root", "--target-dir", "--config", "-C", "-Z", "--color"]),
        "pip" | "pip3" => takes(PIP),
        "uv" => Manager {
            values: &["--directory", "--project", "--python", "--cache-dir", "--config-file"],
            paths: &[&[], &["pip"]],
        },
        "poetry" => takes(&["-C", "--directory", "--project", "-P"]),
        "apt" | "apt-get" => takes(APT),
        "dnf" | "yum" => takes(DNF),
        "apk" => takes(&["-p", "--root", "-X", "--repository"]),
        "go" => takes(&["-C"]),
        "composer" => takes(&["-d", "--working-dir"]),
        "zypper" => takes(&["-R", "--root"]),
        "flatpak" => takes(&["--installation"]),
        "port" => takes(&["-D"]),
        "dotnet" => Manager { values: &[], paths: &[&["tool"]] },
        "rustup" => Manager { values: &[], paths: &[&["toolchain"]] },
        "nix" => Manager { values: &["--extra-experimental-features", "--option", "-I"], paths: &[&["profile"]] },
        "pipx" | "gem" | "bundle" | "brew" | "choco" | "winget" | "scoop" | "nuget" | "mix" | "pacman" | "snap" => takes(&[]),
        _ => return None,
    })
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A build tool's options: those with a value, the plain flags and the flags with a glued value.
struct TargetTool {
    values: &'static [&'static str],
    flag: Regex,
    attached: Regex,
}

static MAKE: LazyLock<TargetTool> = LazyLock::new(|| TargetTool {
    values: &[
        "-C", "-f", "-I", "-o", "-W", "-l", "--directory", "--file", "--makefile", "--include-dir", "--old-file",
        "--assume-old", "--what-if", "--assume-new", "--new-file", "--load-average", "--max-load",
    ],
    flag: pattern(r"^(?:-[BbeikmnpqRrSstw]+|-j[0-9]*|-O[A-Za-z0-9_]*|--(?:keep-going|silent|quiet|just-print|dry-run|always-make|no-print-directory|print-directory|ignore-errors|environment-overrides|no-builtin-rules|no-builtin-variables|warn-undefined-variables|jobs|output-sync|touch|question|stop|no-keep-going))$"),
    attached: pattern(&format!("^-[CfIoWl][^{}]", js::SPACE_CLASS)),
});
static NINJA: LazyLock<TargetTool> = LazyLock::new(|| TargetTool {
    values: &["-C", "-f", "-j", "-k", "-l", "-d", "-t", "-w"],
    flag: pattern(r"^(?:-[nv]+|--verbose|--version)$"),
    attached: pattern(&format!("^-[CfjklDtw][^{}]", js::SPACE_CLASS)),
});

fn is_install(word: &str) -> bool {
    command_name(word).eq_ignore_ascii_case("install")
}

fn option_name(word: &str) -> &str {
    word.split('=').next().unwrap_or(word)
}

/// The words between a manager and its `install` without options; `None` when an option is not in the manager's table or a
/// value option has no word left before `install` to take.
fn subcommand_words<S: AsRef<str>>(between: &[S], values: &[&str]) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = between.iter().map(AsRef::as_ref);
    while let Some(word) = rest.next() {
        if !word.starts_with('-') {
            words.push(word.to_lowercase());
            continue;
        }
        let name = option_name(word);
        if values.contains(&name) {
            if name == word {
                rest.next()?;
            }
        } else if !SHARED_FLAGS.contains(&name) {
            return None;
        }
    }
    Some(words)
}

fn manager_owns<S: AsRef<str>>(manager: &Manager, between: &[S]) -> bool {
    subcommand_words(between, manager.values)
        .is_some_and(|sub| manager.paths.iter().any(|path| path.iter().copied().eq(sub.iter().map(String::as_str))))
}

/// A build tool takes `install` as a target when every option before it is a listed one.
fn target_owns<S: AsRef<str>>(tool: &TargetTool, between: &[S]) -> bool {
    let mut rest = between.iter().map(AsRef::as_ref);
    while let Some(word) = rest.next() {
        if !word.starts_with('-') {
            continue;
        }
        let name = option_name(word);
        if tool.values.contains(&name) {
            if name == word && rest.next().is_none() {
                return false;
            }
        } else if !tool.flag.is_match(name) && !tool.attached.is_match(word) {
            return false;
        }
    }
    true
}

/// `cmake --build DIR ... --target install`: the nearest option before `install` is the target option.
fn cmake_owns<S: AsRef<str>>(between: &[S]) -> bool {
    if between.first().map(AsRef::as_ref) != Some("--build") || between.iter().any(|w| w.as_ref() == "--") {
        return false;
    }
    let option = between.iter().rev().map(AsRef::as_ref).find(|word| word.starts_with('-'));
    matches!(option, Some("--target" | "-t"))
}

fn owns<S: AsRef<str>>(owner: &str, between: &[S]) -> bool {
    let name = command_name(owner).to_lowercase();
    match name.as_str() {
        "git" => true,
        "meson" => between.is_empty(),
        "cmake" => cmake_owns(between),
        "make" | "gmake" => target_owns(&MAKE, between),
        "ninja" => target_owns(&NINJA, between),
        _ => manager(&name).is_some_and(|m| manager_owns(&m, between)),
    }
}

/// `^(?:python\d*(?:\.\d+)*|py)$`.
fn is_python(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == "py" {
        return true;
    }
    let Some(version) = lower.strip_prefix("python") else { return false };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or("");
    major.bytes().all(|b| b.is_ascii_digit()) && parts.all(digits)
}

/// `python -m pip install x`: the module is the manager, and the words after it are the manager's own.
fn python_module<S: AsRef<str>>(between: &[S]) -> Option<(String, &[S])> {
    let flags = between.iter().take_while(|w| PYTHON_FLAGS.contains(&w.as_ref())).count();
    let module = between.get(flags + 1).map_or_else(String::new, |w| w.as_ref().to_lowercase());
    let runs = between.get(flags).is_some_and(|w| w.as_ref() == "-m") && PYTHON_MODULES.contains(&module.as_str());
    runs.then(|| (module, &between[flags + 2..]))
}

fn is_extra_wrapper(name: &str) -> bool {
    WRAPPERS.iter().any(|w| name.eq_ignore_ascii_case(w))
}

fn owner_walk(extra: &dyn Fn(&str) -> bool) -> WalkOptions<'_> {
    WalkOptions { extra_wrapper: Some(extra), operands: OPERANDS, strict: true }
}

/// The index of the command word the owner walk finds past wrappers; `None` when only wrappers and assignments stand.
pub fn owner_lead_index<S: AsRef<str>>(words: &[S]) -> Option<usize> {
    command_word_index(words, &owner_walk(&is_extra_wrapper))
}

/// Whether the `install` word at `at` is an argument of the command before it, and that command owns it.
fn owned<S: AsRef<str>>(words: &[S], at: usize) -> bool {
    let Some(lead) = owner_lead_index(words).filter(|&lead| lead < at) else { return false };
    let between = &words[lead + 1..at];
    let leader = words[lead].as_ref();
    if !is_python(&command_name(leader)) {
        return owns(leader, between);
    }
    python_module(between).is_some_and(|(module, rest)| owns(&module, rest))
}

/// How many words are an `install` word, owned or not.
pub fn install_word_count<S: AsRef<str>>(words: &[S]) -> usize {
    words.iter().filter(|w| is_install(w.as_ref())).count()
}

/// How many `install` words of one command the shell may run as the coreutils copy.
pub fn unowned_installs<S: AsRef<str>>(words: &[S]) -> usize {
    let is_name = |name: &str, _: &[S]| name.eq_ignore_ascii_case("install");
    let leading = lead_index(words, is_name, &owner_walk(&is_extra_wrapper));
    words
        .iter()
        .enumerate()
        .filter(|(i, word)| is_install(word.as_ref()) && (Some(*i) == leading || !owned(words, *i)))
        .count()
}
