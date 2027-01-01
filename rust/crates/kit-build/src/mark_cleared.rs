//! A compile that passed takes away the marks of the crates it proves whole. Its own exit says so, whatever the command
//! around it filters from cargo's output.

use hook_file_rules::broken_crates::{Marker, Markers};
use hook_file_rules::crate_checks::{record_check, CheckRecord};
use kit_base::{paths, Env};
use kit_broker::slots::cargo_targets::Targets;
use kit_broker::slots::queue_order::TEST;
use kit_broker::slots::wait_reason::same_folder;
use kit_broker::slots::write_window::Place;
use kit_store::turn_state::{state_dir, TurnStore};

use crate::command::Judged;

/// The flags that choose targets; a call with none of them compiles those of its subcommand.
const CHOOSING: [&str; 11] =
    ["--lib", "--bin", "--bins", "--test", "--tests", "--example", "--examples", "--bench", "--benches", "--all-targets", "--doc"];
const TEST_PROFILE: [&str; 2] = ["--profile", TEST];

/// The targets a call compiles of the packages it names.
struct Compiled<'a> {
    own: &'a [String],
    tests: bool,
    named: Targets,
    /// It chooses none.
    usual: bool,
}

impl<'a> Compiled<'a> {
    fn by(args: &'a [String], sub: &str) -> Compiled<'a> {
        let own = &args[..args.iter().position(|arg| arg == "--").unwrap_or(args.len())];
        let chooses = |arg: &String| CHOOSING.contains(&arg.split('=').next().unwrap_or(""));
        Compiled { own, tests: sub == TEST, named: Targets::selected_by(args).unwrap_or_default(), usual: !own.iter().any(chooses) }
    }

    fn has(&self, flag: &str) -> bool {
        self.own.iter().any(|arg| arg == flag)
    }

    fn in_test_profile(&self) -> bool {
        self.own.windows(TEST_PROFILE.len()).any(|pair| pair == TEST_PROFILE) || self.has(&TEST_PROFILE.join("="))
    }

    /// `target` as cargo names one that failed: `lib`, `lib test`, `test "name"`.
    fn holds(&self, target: &str) -> bool {
        let (kind, name) = target.split_once(' ').unwrap_or((target, ""));
        let among = |names: &[String]| names.iter().any(|one| one == name.trim_matches('"'));
        self.has("--all-targets")
            || match (kind, name) {
                ("lib", "test") => self.has("--tests") || self.usual && self.tests || self.named.lib && (self.tests || self.in_test_profile()),
                ("test", _) => self.has("--tests") || self.usual && self.tests || among(&self.named.tests),
                ("example", _) => self.has("--examples") || self.usual && self.tests || among(&self.named.examples),
                ("bin", _) => self.has("--bins") || self.usual || among(&self.named.bins),
                _ => false,
            }
    }
}

/// Keeps the pass on record, from which a later failure is dated. An edit made while it compiled may not be in it, so it
/// counts from its start.
pub fn record(scope: &[String], writer: &str, began_ms: i64, at: Place) {
    let root = paths::git_root(at.cwd, at.env);
    if root.is_empty() {
        return;
    }
    let turns = TurnStore { dir: state_dir(at.env, None), uid: None, dry_run: false };
    let pass = CheckRecord { writer: writer.to_string(), ts: began_ms, ok: true, scope: scope.to_vec(), from: Some(began_ms), ..CheckRecord::default() };
    record_check(&turns, &root, &pass, at.env);
}

/// Clears the marks of `scope` whose last failure was before `began_ms` and whose every failed target this call compiled.
/// The library is compiled whenever its crate is, and the others only of a crate the call builds itself, which the scope
/// holds whole.
pub fn clear(args: &[String], judged: &Judged, scope: &[String], began_ms: i64, now_ms: i64, env: &Env) {
    let compiled = Compiled::by(args, &judged.sub);
    // A project's alias chooses targets the command line does not show.
    let builds = |dir: &str| !judged.named.is_empty() && scope.iter().any(|held| same_folder(held, dir));
    let proven = |mark: &Marker| !mark.targets.is_empty() && mark.targets.iter().all(|target| target == "lib" || builds(&mark.crate_dir) && compiled.holds(target));
    Markers::of(env).clear_proven(scope, Some(began_ms), now_ms, &proven);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_target_is_compiled_only_by_a_call_that_builds_it() {
        let holds = |line: &str, target: &str| {
            let args: Vec<String> = line.split(' ').map(str::to_string).collect();
            Compiled::by(&args, &args[0]).holds(target)
        };
        for (line, target) in [
            ("test", "lib test"),
            ("test --lib", "lib test"),
            ("check --lib --profile test", "lib test"),
            ("check --lib --profile=test", "lib test"),
            ("check --tests", "lib test"),
            ("test", "test \"meets\""),
            ("check --test meets", "test \"meets\""),
            ("check --test=meets --lib", "test \"meets\""),
            ("check --all-targets", "example \"shows\""),
            ("check", "bin \"game\""),
        ] {
            assert!(holds(line, target), "{line}: {target}");
        }
        for (line, target) in [
            ("check", "lib test"),
            ("check --lib", "lib test"),
            ("test --test meets", "lib test"),
            ("check", "test \"meets\""),
            ("test --lib", "test \"meets\""),
            ("test --test other", "test \"meets\""),
            ("test --lib -- --tests", "test \"meets\""),
            ("check --lib", "bin \"game\""),
            ("check --tests", "bin \"game\" test"),
            ("check", "build script"),
        ] {
            assert!(!holds(line, target), "{line}: {target}");
        }
    }
}
