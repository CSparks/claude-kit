//! When the service ends or is replaced (server/resident.mjs has the same rules for the web pages).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_copy_name;
use kit_base::Env;

/// Checks left running past their limit before a fresh process takes over; ending this one ends them.
pub const MOST_ABANDONED: usize = 8;
const NATIVE_HOST: &str = "chrome-native-host";

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// An event this recent keeps the service with no look at the processes.
    pub idle: Duration,
    /// How long no Claude process has to be seen before it ends.
    pub gone: Duration,
    pub check: Duration,
    /// How long another service may take to prove itself and take over.
    pub swap: Duration,
    /// How long a replaced service goes on for the calls that began with it: what a hook keeps from before a shell command
    /// is in its memory, and a foreground command runs ten minutes at most.
    pub linger: Duration,
}

impl Timing {
    pub fn of(env: &Env) -> Timing {
        let time = |name: &str, seconds: u64| {
            env.get(name).and_then(|text| text.parse().ok()).map_or(Duration::from_secs(seconds), Duration::from_millis)
        };
        Timing {
            idle: time("KIT_HOOKS_IDLE_MS", 600),
            gone: time("KIT_HOOKS_GONE_MS", 600),
            check: time("KIT_HOOKS_CHECK_MS", 60),
            swap: time("KIT_HOOKS_SWAP_MS", 90),
            linger: time("KIT_HOOKS_LINGER_MS", 660),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    /// No session needs it, or it is switched off.
    End,
    /// A fresh service from this kit folder takes over.
    Replace(String),
}

#[derive(Default)]
pub struct Watch {
    none_since: Option<Instant>,
}

pub struct Facts<'a> {
    pub off: bool,
    pub newer: Option<String>,
    pub root: &'a str,
    pub abandoned: usize,
    pub quiet_for: Duration,
    pub claude_runs: &'a dyn Fn() -> bool,
}

impl Watch {
    pub fn next(&mut self, facts: &Facts, timing: &Timing, now: Instant) -> Step {
        if facts.off {
            return Step::End;
        }
        if let Some(newer) = &facts.newer {
            return Step::Replace(newer.clone());
        }
        if facts.abandoned >= MOST_ABANDONED {
            return Step::Replace(facts.root.to_string());
        }
        if facts.quiet_for < timing.idle || (facts.claude_runs)() {
            self.none_since = None;
            return Step::Stay;
        }
        let since = *self.none_since.get_or_insert(now);
        if now.duration_since(since) < timing.gone { Step::Stay } else { Step::End }
    }
}

/// The published kit folder `current` names when it is another than `root`; none for a checkout.
pub fn newer_runtime(root: &str) -> Option<String> {
    let style = Style::native();
    if !is_sealed_copy_name(jspath::basename(style, root)) {
        return None;
    }
    let current = jspath::realpath(&jspath::join(style, &[&jspath::dirname(style, root), "current"]))?;
    let own = jspath::realpath(root)?;
    (current != own && Path::new(&current).is_dir()).then_some(current)
}

/// This program in another kit folder; `None` when that one has none.
pub fn program_in(root: &str, own_root: &str, program: &str) -> Option<String> {
    let style = Style::native();
    let (own, program) = (jspath::normalize(style, own_root), jspath::normalize(style, program));
    let Some(below) = program.strip_prefix(&own) else { return (root == own_root).then_some(program) };
    let other = jspath::join(style, &[root, below]);
    fs::exists(&other).unwrap_or(false).then_some(other)
}

#[cfg(windows)]
fn sees_claude(_cwd: &str, _env: &Env) -> bool {
    let session = |line: &Option<String>| line.as_ref().is_none_or(|line| !line.contains(NATIVE_HOST));
    crate::processes::command_lines_of("claude.exe").is_none_or(|lines| lines.iter().any(session))
}

#[cfg(unix)]
fn sees_claude(cwd: &str, env: &Env) -> bool {
    let session = |line: &str| {
        let program = line.split_whitespace().next().unwrap_or("");
        program.rsplit('/').next() == Some("claude") && !line.contains(NATIVE_HOST)
    };
    let found = kit_base::exec::run_status("ps", &["-eo", "args="], cwd, env);
    found.code != 0 || found.out.lines().any(session)
}

/// True while a Claude process runs. Doubt is a yes, so the service is never ended on a guess.
pub fn claude_runs(cwd: &str, env: &Env) -> bool {
    env.get("KIT_HOOKS_CLAUDE_CHECK") != Some("none") && sees_claude(cwd, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    const TIMING: Timing =
        Timing { idle: Duration::from_secs(10), gone: Duration::from_secs(10), check: Duration::from_secs(1), swap: Duration::ZERO, linger: Duration::ZERO };

    fn facts(quiet: u64, claude_runs: &dyn Fn() -> bool) -> Facts<'_> {
        Facts { off: false, newer: None, root: "/kit", abandoned: 0, quiet_for: Duration::from_secs(quiet), claude_runs }
    }

    #[test]
    fn it_stays_while_events_come_or_claude_runs_and_ends_a_while_after() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut watch = Watch::default();
        assert_eq!(watch.next(&facts(3, &|| panic!("no look at the processes")), &TIMING, at(0)), Step::Stay);
        assert_eq!(watch.next(&facts(60, &|| true), &TIMING, at(60)), Step::Stay);
        assert_eq!(watch.next(&facts(70, &|| false), &TIMING, at(70)), Step::Stay);
        assert_eq!(watch.next(&facts(75, &|| true), &TIMING, at(75)), Step::Stay);
        assert_eq!(watch.next(&facts(80, &|| false), &TIMING, at(80)), Step::Stay, "the count starts again");
        assert_eq!(watch.next(&facts(90, &|| false), &TIMING, at(90)), Step::End);
    }

    #[test]
    fn a_newer_kit_too_many_stuck_checks_and_the_switch_end_it_at_once() {
        let mut watch = Watch::default();
        let busy = || true;
        assert_eq!(watch.next(&Facts { newer: Some("/new".into()), ..facts(0, &busy) }, &TIMING, Instant::now()), Step::Replace("/new".into()));
        assert_eq!(watch.next(&Facts { abandoned: MOST_ABANDONED, ..facts(0, &busy) }, &TIMING, Instant::now()), Step::Replace("/kit".into()));
        assert_eq!(watch.next(&Facts { off: true, newer: Some("/new".into()), ..facts(0, &busy) }, &TIMING, Instant::now()), Step::End);
    }

    #[test]
    fn a_checkout_is_never_replaced_and_a_program_moves_with_its_kit() {
        let dir = TempDir::new("life");
        assert_eq!(newer_runtime(&dir.path("claude-kit")), None);
        let new = dir.write("bbb2222/bin/hook-service", "x");
        assert_eq!(program_in(&dir.path("bbb2222"), &dir.path("aaa1111"), &dir.path("aaa1111/bin/hook-service")).map(|p| jspath::slashed(&p)), Some(jspath::slashed(&new)));
        assert_eq!(program_in(&dir.path("ccc3333"), &dir.path("aaa1111"), &dir.path("aaa1111/bin/hook-service")), None);
    }
}
