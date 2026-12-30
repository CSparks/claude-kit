//! A real publish as a `builds --run`, ended by `builds --cancel` and by its limit. The runtime folder, the service's folder
//! and the home are the test's own.

mod checkout;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use checkout::{Checkout, PROGRAM};
use kit_base::published_link::current_sha;

/// How long the program that stands for the hook service takes to go over to a new copy.
const SERVICE_S: u64 = 6;
/// Above what the program and the publish around it need.
const LONGEST_LOOK: Duration = Duration::from_secs(90);
/// Longer than a publish that nothing stops would need after its build.
const MOVES_WITHIN: Duration = Duration::from_secs(5);

fn write(at: &Checkout, file: &str, text: &str) {
    let path = at.0.join(file);
    fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    fs::write(path, text).expect("written");
}

/// Commits everything and gives the short sha.
fn commit(at: &Checkout) -> String {
    let git = |args: &[&str]| {
        let own = ["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];
        let ran = Command::new("git").args(own).args(args).current_dir(&at.0).output().expect("git");
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        String::from_utf8_lossy(&ran.stdout).trim().to_string()
    };
    git(&["add", "-A"]);
    git(&["commit", "-qm", "turn"]);
    git(&["rev-parse", "--short", "HEAD"])
}

/// A kit whose one program is `main`, built after `build`.
fn kit(name: &str, main: &str, build: &str) -> Checkout {
    let at = Checkout::new(name);
    write(&at, ".gitignore", "/runtime\n/slots\n/cache\n/home\n/service\ntarget\n*.mark\n");
    write(&at, "scripts/lib.txt", "one\n");
    write(&at, "rust/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"hook-service\"]\n");
    write(&at, "rust/published-programs.json", r#"{ "hook-service": ["hook-service"] }"#);
    write(&at, "rust/hook-service/Cargo.toml", "[package]\nname = \"hook-service\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    write(&at, "rust/hook-service/src/main.rs", main);
    write(&at, "rust/hook-service/build.rs", build);
    write(&at, "service/service.json", "{}");
    write(&at, "registry.json", "{}");
    at
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The command of a run that publishes, or goes back, as the npm script does.
fn publish(at: &Checkout, script: &str, more: &str) -> String {
    let root = slashes(&at.0);
    format!(
        "export CLAUDE_HOME=\"{root}/home/.claude\" CLAUDE_KIT_HOOK_SERVICE_DIR=\"{root}/service\" CLAUDE_KIT_REGISTRY=\"{root}/registry.json\" npm_lifecycle_event={script}; \"{}\" publish --repo \"{root}\" {more}",
        slashes(Path::new(PROGRAM))
    )
}

fn wait_for(what: &str, is_there: impl Fn() -> bool) {
    let began = Instant::now();
    while !is_there() {
        assert!(began.elapsed() < LONGEST_LOOK, "{what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn last_id(at: &Checkout) -> String {
    at.records().last().expect("a run")["id"].as_str().expect("an id").to_string()
}

#[test]
fn a_publish_cancelled_while_it_builds_never_goes_live() {
    let at = kit("cancelled publish", "fn main() {}\n", "");
    let mark = slashes(&at.0.join("built.mark"));
    write(&at, "rust/hook-service/build.rs", &format!("fn main() {{ std::fs::write({mark:?}, \"\").unwrap(); std::thread::sleep(std::time::Duration::from_secs(3)); }}\n"));
    commit(&at);
    let runtime = slashes(&at.0.join("runtime"));
    let started = at.builds(&["--run", &publish(&at, "publish:runtime", ""), "--out", "target/x.txt", "--timeout", "1"]);
    assert_eq!(started.code, Some(2), "{}{}", started.out, started.err);
    wait_for("the build", || Path::new(&mark).exists());
    let ended = at.builds(&["--cancel", &last_id(&at)]);
    assert!(ended.code == Some(0) && ended.out.contains("cancelled by s1|a1") && ended.out.contains("NOTHING WENT LIVE in this run: `current` leads to no copy, as before it"), "{}{}", ended.out, ended.err);
    thread::sleep(MOVES_WITHIN);
    assert_eq!(current_sha(&runtime), "", "{}", at.output("target/x.txt"));
}

#[test]
fn a_publish_that_moves_current_is_not_cut_off_and_the_answer_says_it_is_live() {
    let at = kit("live publish", &format!("fn main() {{ std::thread::sleep(std::time::Duration::from_secs({SERVICE_S})); }}\n"), "fn main() {}\n");
    let first = commit(&at);
    let runtime = slashes(&at.0.join("runtime"));
    let started = at.builds(&["--run", &publish(&at, "publish:runtime", ""), "--out", "target/x.txt", "--timeout", "1"]);
    assert_eq!(started.code, Some(2), "{}{}", started.out, started.err);
    wait_for("a live copy", || current_sha(&runtime) == first);
    let ended = at.builds(&["--cancel", &last_id(&at)]);
    assert!(ended.code == Some(64) && ended.out.contains("was NOT cancelled: it came to its own end first") && ended.out.contains("ended with exit 0"), "{}{}", ended.out, ended.err);
    assert!(ended.out.contains(&format!("\nLIVE: `current` leads to {first}\n")) && ended.out.contains(&format!("[builds] LIVE: `current` leads to {first}; before this run it led to no copy")), "{}", ended.out);

    write(&at, "scripts/lib.txt", "two\n");
    let second = commit(&at);
    let run = at.builds(&["--run", &publish(&at, "publish:runtime", ""), "--out", "target/y.txt", "--timeout", "120"]);
    assert_eq!((run.code, current_sha(&runtime)), (Some(0), second.clone()), "{}{}", run.out, run.err);
    let back = at.builds(&["--run", &publish(&at, "publish:back", "--back"), "--out", "target/z.txt", "--limit", "3", "--timeout", "120"]);
    assert_eq!((back.code, current_sha(&runtime)), (Some(0), first.clone()), "{}{}", back.out, back.err);
    assert!(back.out.contains("past its limit, at a step that is not cut off") && back.out.contains(&format!("LIVE: `current` leads to {first}; before this run it led to {second}")), "{}", back.out);
}
