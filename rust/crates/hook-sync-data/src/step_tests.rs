//! The push of two diverged histories with a git that fails at each single step in turn: whatever step it is, nobody's
//! work is lost, the state before stays reachable and the next run finishes the job. A test starts at most 1,000 gits, 5 at
//! a time; each ends by itself.

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use hook_core::testing::TempDir;
use kit_base::runner::{run_program, Program};
use kit_base::Env;

use crate::git::Repo;

/// How the chosen git call fails.
#[derive(Clone, Copy, PartialEq)]
pub enum Fault {
    /// It does nothing and exits with this code, -1 for one that never ran.
    Before(i32),
    /// It does its work and is then reported as ended.
    After,
}

thread_local! {
    static CHOSEN: Cell<Option<(usize, Fault)>> = const { Cell::new(None) };
}

/// The fault of this call, when it is the chosen one.
pub fn next_fault() -> Option<Fault> {
    let (left, fault) = CHOSEN.get()?;
    CHOSEN.set(left.checked_sub(1).map(|left| (left, fault)));
    (left == 0).then_some(fault)
}

pub fn machine_env(home: &str) -> Env {
    // The machine's PATH is what starts git; its own configuration is left out.
    let mut env = Env::default();
    for (name, value) in std::env::vars().filter(|(name, _)| ["PATH", "SYSTEMROOT", "PATHEXT"].contains(&name.to_uppercase().as_str())) {
        env.set(&name, &value);
    }
    for name in ["HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR"] {
        env.set(name, home);
    }
    for who in ["AUTHOR", "COMMITTER"] {
        env.set(&format!("GIT_{who}_NAME"), "t");
        env.set(&format!("GIT_{who}_EMAIL"), "t@t");
    }
    env.set("GIT_CONFIG_NOSYSTEM", "1");
    env
}

pub fn git(dir: &str, env: &Env, args: &[&str]) -> String {
    let ran = run_program(&Program { program: "git", args, cwd: dir, env, stdin: None, limit_ms: None });
    assert!(ran.succeeded(), "git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    String::from_utf8_lossy(&ran.stdout).trim().to_string()
}

pub fn commit(dir: &str, env: &Env, files: &[(&str, &str)], message: &str) {
    for (name, text) in files {
        let file = Path::new(dir).join(name);
        fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
        fs::write(file, text).expect("file");
    }
    git(dir, env, &["add", "-A"]);
    git(dir, env, &["commit", "-q", "-m", message]);
}

/// Steps tried at the same time.
const AT_ONCE: usize = 5;
const THIRDS: usize = 3;
/// The push of diverged histories takes more git calls than this.
const FEWEST_STEPS: usize = 10;
const FILES: [&str; 6] = ["a.md", "kept.md", "local.md", "log.jsonl", "projects/two/x.md", "remote.md"];
const LINES: [&str; 3] = ["{\"n\":0}", "{\"n\":\"local\"}", "{\"n\":\"remote\"}"];

/// `data` and `remote.git`, each with a commit the other lacks, both of which end the same log file differently.
pub fn diverged(dir: &str, env: &Env) {
    let at = |name: &str| format!("{dir}/{name}");
    for name in ["remote.git", "data"] {
        fs::create_dir_all(at(name)).expect("folder");
    }
    git(&at("remote.git"), env, &["init", "-q", "--bare", "-b", "main"]);
    git(&at("data"), env, &["init", "-q", "-b", "main"]);
    git(&at("data"), env, &["config", "core.autocrlf", "false"]);
    git(&at("data"), env, &["remote", "add", "origin", "../remote.git"]);
    commit(&at("data"), env, &[("a.md", "one\n"), ("kept.md", "k\n"), ("log.jsonl", "{\"n\":0}\n"), ("projects/two/x.md", "x\n")], "seed");
    git(&at("data"), env, &["push", "-q", "-u", "origin", "main"]);
    git(dir, env, &["clone", "-q", "-c", "core.autocrlf=false", "remote.git", "other"]);
    commit(&at("other"), env, &[("remote.md", "r\n"), ("log.jsonl", "{\"n\":0}\n{\"n\":\"remote\"}\n")], "theirs");
    git(&at("other"), env, &["push", "-q"]);
    commit(&at("data"), env, &[("a.md", "one\ntwo\n"), ("local.md", "l\n"), ("log.jsonl", "{\"n\":0}\n{\"n\":\"local\"}\n")], "ours");
    fs::write(at("data/projects/two/x.md"), "in flight\n").expect("an edit of another session");
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for entry in fs::read_dir(from).expect("folder").flatten() {
        let into = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &into);
        } else {
            fs::copy(entry.path(), into).expect("copy");
        }
    }
}

/// True when the commit holds every file and line of both sides.
pub fn complete(dir: &str, env: &Env, commit: &str) -> bool {
    let files = git(dir, env, &["ls-tree", "-r", "--name-only", commit]);
    let show = |name: &str| git(dir, env, &["show", &format!("{commit}:{name}")]);
    let log = show("log.jsonl");
    files.lines().eq(FILES) && LINES.iter().all(|line| log.lines().any(|l| l == *line)) && show("a.md") == "one\ntwo"
}

struct Seed {
    dir: String,
    env: Env,
    old: String,
    theirs: String,
}

/// Runs the push with a fault at `step`: whether the run got that far, and what went wrong.
fn one_step(seed: &Seed, step: usize, fault: Fault) -> (bool, Vec<String>) {
    let Seed { env, old, theirs, .. } = seed;
    let dir = format!("{}-run{step}", seed.dir);
    let (data, remote) = (format!("{dir}/data"), format!("{dir}/remote.git"));
    for (name, into) in [("data", &data), ("remote.git", &remote)] {
        copy(&Path::new(&seed.dir).join(name), Path::new(into));
    }
    // The index takes in the copies' times.
    git(&data, env, &["status", "--porcelain"]);
    let repo = Repo { root: &data, env };
    CHOSEN.set(Some((step, fault)));
    let answer = repo.sync_push();
    let reached = CHOSEN.take().is_none();

    let (head, pushed) = (git(&data, env, &["rev-parse", "HEAD"]), git(&remote, env, &["rev-parse", "main"]));
    let mut wrong = Vec::new();
    let mut expect = |holds: bool, what: &str| {
        if !holds {
            wrong.push(format!("step {step} {what}: {answer:?}"));
        }
    };
    expect(pushed == *theirs || complete(&remote, env, "main"), "pushed a loss");
    expect(head == *old || complete(&data, env, "HEAD"), "moved to a loss");
    expect(answer.is_err() || pushed != *theirs, "did not push and said it did");
    expect(fs::read_to_string(format!("{data}/projects/two/x.md")).is_ok_and(|text| text == "in flight\n"), "lost an uncommitted edit");
    // With nothing moved the next run is the one without a fault, which ends the steps.
    if head != *old {
        expect(!git(&data, env, &["for-each-ref", "--contains", old]).is_empty(), "left the state before unnamed");
        if answer.is_err() {
            expect(repo.sync_push().is_ok() && complete(&remote, env, "main"), "was not made good by the next run");
        }
    }
    fs::remove_dir_all(&dir).expect("cleanup");
    (reached, wrong)
}

/// Every third step from `first` on, so that each test stays short on a busy machine.
fn a_third_of_the_steps(fault: Fault, first: usize) {
    let temp = TempDir::new("sync-steps");
    let env = machine_env(&temp.path(""));
    let dir = temp.path("seed");
    diverged(&dir, &env);
    let old = git(&format!("{dir}/data"), &env, &["rev-parse", "HEAD"]);
    let theirs = git(&format!("{dir}/remote.git"), &env, &["rev-parse", "main"]);
    let seed = Seed { dir, env, old, theirs };
    let (next, end) = (AtomicUsize::new(first), AtomicUsize::new(usize::MAX));
    let wrong = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..AT_ONCE)
            .map(|_| {
                scope.spawn(|| {
                    let mut wrong = Vec::new();
                    loop {
                        let step = next.fetch_add(THIRDS, Ordering::Relaxed);
                        if step >= end.load(Ordering::Relaxed) {
                            return wrong;
                        }
                        let (reached, found) = one_step(&seed, step, fault);
                        wrong.extend(found);
                        if !reached {
                            end.fetch_min(step, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        runs.into_iter().flat_map(|run| run.join().expect("a run")).collect::<Vec<_>>()
    });
    let end = end.into_inner();
    assert!(end > FEWEST_STEPS, "only {end} steps were tried");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

macro_rules! step_tests {
    ($($name:ident: $fault:expr, $first:expr;)*) => { $(#[test] fn $name() { a_third_of_the_steps($fault, $first); })* };
}

step_tests! {
    a_step_that_exits_with_an_error_loses_nothing_0: Fault::Before(1), 0;
    a_step_that_exits_with_an_error_loses_nothing_1: Fault::Before(1), 1;
    a_step_that_exits_with_an_error_loses_nothing_2: Fault::Before(1), 2;
    a_step_that_never_ran_loses_nothing_0: Fault::Before(-1), 0;
    a_step_that_never_ran_loses_nothing_1: Fault::Before(-1), 1;
    a_step_that_never_ran_loses_nothing_2: Fault::Before(-1), 2;
    a_step_ended_after_its_work_loses_nothing_0: Fault::After, 0;
    a_step_ended_after_its_work_loses_nothing_1: Fault::After, 1;
    a_step_ended_after_its_work_loses_nothing_2: Fault::After, 2;
}
