//! Which queued builds one compile serves. Two builds share when everything but the targets they name is alike: the
//! folders, packages, features, profile, platform and environment. Their compile then names the targets of both.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use kit_base::Env;
use kit_store::tool_writes::hash_of;
use regex::Regex;
use serde_json::{json, Map, Value};

/// What is compiled depends on these.
const SHAPING_VALUE: [&str; 7] = ["-p", "--package", "-F", "--features", "--profile", "--target", "--manifest-path"];
const SHAPING: [&str; 7] = ["--all-features", "--no-default-features", "--release", "-r", "--locked", "--offline", "--frozen"];
/// What is compiled does not depend on these.
const FREE_VALUE: [&str; 5] = ["-j", "--jobs", "--message-format", "--color", "--target-dir"];
const FREE: [&str; 6] = ["--no-fail-fast", "--no-run", "--keep-going", "-v", "-vv", "--verbose"];
const TARGET_VALUE: [&str; 4] = ["--test", "--example", "--bin", "--bench"];
const TARGET: [&str; 6] = ["--lib", "--tests", "--examples", "--bins", "--benches", "--all-targets"];
/// Targets compiled without the packages' dev-dependencies, so with other features of what they depend on.
const PLAIN: [&str; 3] = ["--lib", "--bins", "--bin"];

pub const KEY: &str = "roundKey";
pub const TARGETS: &str = "roundTargets";

static JOBS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-j[0-9]+$").expect("fixed pattern"));
static SHAPING_ENV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(CARGO_|RUSTC|RUSTDOC|RUSTFLAGS$|RUSTUP_TOOLCHAIN$)").expect("fixed pattern"));
static FREE_ENV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^CARGO_(BUILD_JOBS|HOME|LOG|TARGET_DIR|TERM_\w+)$").expect("fixed pattern"));

/// What one build shares by, and the targets it names, each as one flag with its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub key: String,
    pub targets: BTreeSet<String>,
    /// The subcommand of the shared compile.
    pub sub: &'static str,
    shaping: Vec<String>,
}

fn is_named(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && !value.contains('*')
}

impl Share {
    /// `None` for a build that compiles alone: a flag not named above, one whose output does not say when its sources are
    /// read (`--quiet`), a program chosen by cargo, or doc tests.
    pub fn of(args: &[String], sub: &str, cwd: &str, target_dir: &str, env: &Env) -> Option<Share> {
        let compiled = match sub {
            "test" => "test",
            "check" => "check",
            "build" | "run" => "build",
            _ => return None,
        };
        let (first, rest) = args.split_first()?;
        if target_dir.is_empty() || !(first == sub || sub.strip_prefix(first.as_str()).is_some_and(|_| first.len() == 1)) {
            return None;
        }
        let (mut targets, mut shaping) = (BTreeSet::new(), Vec::new());
        let mut own = rest.iter().take_while(|arg| *arg != "--");
        while let Some(arg) = own.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if arg.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            let mut value = || inline.clone().or_else(|| own.next().cloned()).filter(|value| is_named(value));
            if TARGET_VALUE.contains(&flag) {
                targets.insert(format!("{flag}={}", value()?));
            } else if TARGET.contains(&flag) {
                targets.insert(flag.to_string());
            } else if SHAPING_VALUE.contains(&flag) {
                let long = match flag {
                    "-p" => "--package",
                    "-F" => "--features",
                    long => long,
                };
                shaping.push(format!("{long}={}", value()?));
            } else if SHAPING.contains(&flag) {
                shaping.push(if flag == "-r" { "--release" } else { flag }.to_string());
            } else if FREE_VALUE.contains(&flag) {
                value()?;
            } else if !FREE.contains(&flag) && !JOBS.is_match(flag) && (flag.starts_with('-') || !["test", "run"].contains(&sub)) {
                return None;
            }
        }
        // Without a target `cargo run` picks its program itself, and `cargo test` compiles doc tests after the others ran.
        if ["run", "test"].contains(&sub) && targets.is_empty() {
            return None;
        }
        shaping.sort();
        let is_plain = |target: &String| PLAIN.contains(&target.split('=').next().unwrap_or(""));
        let with_dev = compiled == "test" || !targets.iter().all(is_plain);
        let mut shaping_env: Vec<String> =
            env.iter().filter(|(name, _)| SHAPING_ENV.is_match(name) && !FREE_ENV.is_match(name)).map(|(name, value)| format!("{name}={value}")).collect();
        shaping_env.sort();
        // Hashed, for a variable may hold a registry's token.
        let all = json!([compiled, targets.is_empty(), with_dev, cwd.to_lowercase(), target_dir.to_lowercase(), shaping, shaping_env]);
        Some(Share { key: hash_of(all.to_string().as_bytes()), targets, sub: compiled, shaping })
    }

    /// Writes the fields a ticket carries.
    pub fn mark(&self, ticket: &mut Map<String, Value>) {
        ticket.insert(KEY.into(), self.key.clone().into());
        ticket.insert(TARGETS.into(), self.targets.iter().cloned().collect());
    }

    /// The targets a queued `ticket` names, `None` when it does not share with this build.
    pub fn asked_by(&self, ticket: &Value) -> Option<BTreeSet<String>> {
        (ticket.get(KEY)?.as_str()? == self.key).then(|| ticket.get(TARGETS)?.as_array().map(|all| all.iter().filter_map(|one| one.as_str().map(str::to_string)).collect()))?
    }

    /// The call that compiles `targets` and runs nothing. One member's fault keeps no other's target from being compiled where
    /// cargo can go on; `cargo test` knows no such flag.
    pub fn compile_call(&self, targets: &BTreeSet<String>) -> Vec<String> {
        let start = [self.sub, if self.sub == "test" { "--no-run" } else { "--keep-going" }].map(str::to_string);
        start.into_iter().chain(self.shaping.iter().cloned()).chain(targets.iter().cloned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(line: &str, env: &[(&str, &str)]) -> Option<Share> {
        let args: Vec<String> = line.split(' ').map(str::to_string).collect();
        Share::of(&args, args[0].as_str(), "D:/game", "D:/game/target", &Env::from_pairs(env.iter().copied()))
    }

    #[test]
    fn builds_that_differ_in_targets_alone_share_one_compile() {
        let lib = share("test -p game --lib tests::one -j 4", &[]).unwrap();
        for line in ["test --lib --package=game", "test --test aim -p game -- --nocapture", "test -p game --example=yard --no-run"] {
            assert_eq!(share(line, &[("CARGO_TERM_COLOR", "always"), ("CARGO_LOG", "cargo::core=info")]).unwrap().key, lib.key, "{line}");
        }
        for line in ["test -p other --lib", "test -p game --lib --release", "check -p game --lib", "build -p game --lib", "test -p game --lib -F fast"] {
            assert_ne!(share(line, &[]).unwrap().key, lib.key, "{line}");
        }
        assert_ne!(share("test -p game --lib", &[("RUSTFLAGS", "-g")]).unwrap().key, lib.key);
        assert_ne!(share("check --lib", &[]).unwrap().key, share("check --lib --test aim", &[]).unwrap().key, "with dev-dependencies and without");
        assert_eq!(share("run --example yard", &[]).unwrap().key, share("build --example aim", &[]).unwrap().key);
        for line in ["run", "test", "test -p game", "test aims", "test --doc", "test -q --lib", "test --lib --config a=1", "build game", "bench", "test -p g* --lib"] {
            assert_eq!(share(line, &[]), None, "{line}");
        }
    }

    #[test]
    fn a_ticket_carries_no_value_of_the_environment_and_the_compile_names_all_targets() {
        let one = share("test -p game --lib", &[("CARGO_REGISTRY_TOKEN", "secret")]).unwrap();
        let mut ticket = Map::new();
        share("test -p game --test aim", &[("CARGO_REGISTRY_TOKEN", "secret")]).unwrap().mark(&mut ticket);
        let ticket = Value::Object(ticket);
        assert!(!ticket.to_string().contains("secret"));
        let mut targets = one.asked_by(&ticket).unwrap();
        targets.extend(one.targets.clone());
        assert_eq!(one.compile_call(&targets), ["test", "--no-run", "--package=game", "--lib", "--test=aim"]);
        assert_eq!(one.asked_by(&json!({ "roundKey": "other", "roundTargets": [] })), None);
        let build = share("run -p game --bin yard", &[]).unwrap();
        assert_eq!(build.compile_call(&build.targets), ["build", "--keep-going", "--package=game", "--bin=yard"]);
    }
}
