//! The one line of the machine. One test: the line belongs to the whole process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use kit_background_facts::line::{close, turn_file, AT_ONCE};
use kit_background_facts::{ask, Kind};
use kit_base::private_dir::{open_to_lock, private_dir};
use kit_base::process_info::process_info;
use kit_base::runner::{run_program, Program};
use kit_base::Env;

const SESSIONS: usize = 10;
const OF_A_PROJECT: [Kind; 6] = [kind("git"), kind("earlier"), kind("broker"), kind("ended"), kind("shells"), kind("concerns")];
const OF_THE_MACHINE: [Kind; 3] = [kind("drift"), kind("agents"), kind("tickets")];
const TREE: Kind = Kind { name: "tree", stale_after_ms: 1_000_000, limit_ms: 3_000 };
const NOW: i64 = 1_000_000;
const PATIENCE: Duration = Duration::from_secs(30);

static RUNNING: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
static RUNS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);

const fn kind(name: &'static str) -> Kind {
    Kind { name, stale_after_ms: 1_000_000, limit_ms: 5_000 }
}

/// Stands in for a run that starts programs: it counts itself and those beside it.
fn stand_in(kind: &'static str, repo: &str, env: &Env) {
    ask(find(kind), repo, env, NOW, move |run| {
        MOST.fetch_max(RUNNING.fetch_add(1, SeqCst) + 1, SeqCst);
        std::thread::sleep(Duration::from_millis(5));
        *RUNS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().entry(format!("{kind} {}", run.repo)).or_default() += 1;
        RUNNING.fetch_sub(1, SeqCst);
        Some("done".into())
    });
}

fn find(name: &str) -> &'static Kind {
    OF_A_PROJECT.iter().chain(&OF_THE_MACHINE).find(|kind| kind.name == name).expect("a kind")
}

fn runs() -> HashMap<String, usize> {
    RUNS.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

fn wait_for(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Starts two programs, a node and its child, and sees both ended.
#[test]
fn ten_sessions_of_ten_projects_run_two_facts_at_a_time_and_each_once() {
    let state = std::env::temp_dir().join(format!("kit-facts-line-{}", std::process::id()));
    std::fs::create_dir_all(&state).expect("a folder");
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &state.to_string_lossy());
    let dir = private_dir("facts", &env);

    // Another service has both turns.
    let turns: Vec<_> = (0..AT_ONCE).map(|worker| open_to_lock(&turn_file(&dir, worker)).expect("a file")).collect();
    turns.iter().for_each(|turn| turn.lock().expect("free"));
    std::thread::scope(|scope| {
        for session in 0..SESSIONS {
            let env = env.clone();
            scope.spawn(move || {
                let project = format!("/project-{session}");
                OF_A_PROJECT.iter().for_each(|kind| stand_in(kind.name, &project, &env));
                OF_THE_MACHINE.iter().for_each(|kind| stand_in(kind.name, "", &env));
            });
        }
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(runs().len(), 0, "a run went on beside those of another service");
    drop(turns);

    let all = SESSIONS * OF_A_PROJECT.len() + OF_THE_MACHINE.len();
    wait_for("the line to end", || runs().len() == all);
    assert!(runs().values().all(|count| *count == 1), "{:?}", runs());
    assert_eq!(MOST.load(SeqCst), AT_ONCE);

    // A program with no limit of its own, whose child keeps on, ends with the run's limit.
    let script = "const c = require('child_process').spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)'], \
        { stdio: 'inherit', detached: process.platform === 'win32' }); console.log(c.pid); setTimeout(() => {}, 60000);";
    ask(&TREE, "", &env, NOW, move |run| {
        let ran = run_program(&Program { program: "node", args: &["-e", script], cwd: ".", env: &run.env, stdin: None, limit_ms: None });
        let after = run_program(&Program { program: "node", args: &["-e", ""], cwd: ".", env: &run.env, stdin: None, limit_ms: None });
        assert_eq!((run.env.starts(), after.succeeded()), (1, false), "none starts past the limit");
        Some(String::from_utf8_lossy(&ran.stdout).trim().to_string())
    });
    let child = || ask(&TREE, "", &env, NOW + 1, |_| None);
    wait_for("the program to be ended", || child().is_some());
    let pid: u32 = child().expect("known").value.parse().expect("the child's pid");
    std::thread::sleep(Duration::from_millis(500));
    assert!(process_info(pid, ".", &Env::from_process()).is_none(), "what the program started still runs");

    // A process that ends with its answer starts none, and leaves the fact to the others.
    close();
    stand_in("git", "/one-more", &env);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(runs().len(), all);
    let claim = std::fs::read_dir(&dir).expect("the facts").flatten().map(|file| file.path().to_string_lossy().into_owned()).filter(|file| file.ends_with(".claim"));
    assert!(claim.map(|file| open_to_lock(&file).expect("a file")).all(|claim| claim.try_lock().is_ok()));
    let _ = std::fs::remove_dir_all(&state);
}
