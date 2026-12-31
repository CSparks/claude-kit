//! The program with real cargo and a small crate: what an agent sees of its own command, and which runner carries it out.
#![cfg(windows)]

mod support;

use std::io::{BufRead, BufReader};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use kit_broker::builds::build_run::find_real;
use regex::Regex;
use support::{kit_root, Fixture};

fn cargo(at: &Fixture, cwd: &str, args: &[&str]) -> Command {
    let mut run = Command::new(find_real("cargo", &at.env, &kit_root(), cwd).expect("the real cargo"));
    run.args(args).current_dir(cwd).env_clear().envs(at.env.iter());
    run
}

/// The errors with the runner's own lines, every time, and cargo's word of another cargo on this machine taken out.
fn said(output: &Output) -> String {
    let is_own = |line: &&str| !line.starts_with("[build-") && !line.contains("Blocking waiting for file lock on package cache");
    let times = Regex::new(r"[0-9]+\.[0-9]+s|thread '[^']+' \([0-9]+\)").unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    times.replace_all(&text.lines().filter(is_own).collect::<Vec<_>>().join("\n"), "-").into_owned()
}

fn printed(output: &Output) -> String {
    let times = Regex::new(r"[0-9]+\.[0-9]+s|thread '[^']+' \([0-9]+\)").unwrap();
    times.replace_all(&String::from_utf8_lossy(&output.stdout), "-").into_owned()
}

#[test]
fn output_and_exit_code_equal_those_of_plain_cargo() {
    let at = Fixture::new("equal", 4);
    let game = at.game();
    // Two tests at once report in either order.
    let calls: [&[&str]; 5] =
        [&["test", "--lib"], &["test", "--lib", "--", "--include-ignored", "--test-threads=1"],&["test", "--test", "aim", "--", "--nocapture"], &["check"], &["build", "--message-format", "short"]];
    for args in calls {
        // The first call compiles, so the two compared find the same folder.
        cargo(&at, &game, args).output().unwrap();
        let plain = cargo(&at, &game, args).output().unwrap();
        let ours = at.rust(&game, args).output().unwrap();
        assert_eq!(ours.status.code(), plain.status.code(), "{args:?}: {}", String::from_utf8_lossy(&ours.stderr));
        assert_eq!(printed(&ours), printed(&plain), "{args:?}");
        assert_eq!(said(&ours), said(&plain), "{args:?}");
    }
    let ran = at.rust(&game, &["run", "-q"]).output().unwrap();
    assert_eq!((ran.status.code(), printed(&ran).trim()), (Some(7), "played 1"));

    at.write("game/src/lib.rs", "pub fn one() -> u32 {\n    \"one\"\n}\n");
    let plain = cargo(&at, &game, &["check", "--lib"]).output().unwrap();
    let ours = at.rust(&game, &["check", "--lib"]).output().unwrap();
    assert_eq!((ours.status.code(), said(&ours)), (plain.status.code(), said(&plain)));
    assert!(said(&ours).contains("mismatched types"), "{}", said(&ours));
    assert!(at.holds().is_empty() && at.tickets().is_empty());
}

#[test]
fn the_budget_file_picks_the_runner_at_every_build() {
    let at = Fixture::new("switch", 4);
    let game = at.game();
    // The Rust runner writes a line as a build starts and one as it ends.
    let events = |at: &Fixture| at.log().iter().map(|line| line["event"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let call = ["check"];
    assert!(at.node(&game, &call).output().unwrap().status.success());
    assert!(events(&at).is_empty(), "the Node runner, asked itself, builds unless a project names the other");
    at.write("budget.json", &serde_json::json!({ "runner": { (at.root.to_string_lossy().to_uppercase()): "rust" } }).to_string());
    assert!(at.node(&game, &call).output().unwrap().status.success());
    assert_eq!(events(&at), ["start", "end"]);
    let missing = at.node(&game, &call).env("CLAUDE_KIT_BUILD_PROGRAM", "D:/no-such/kit-build.exe").output().unwrap();
    assert!(missing.status.success());
    assert_eq!(events(&at), ["start", "end", "fell-back"]);
    at.write("budget.json", r#"{ "runner": { "D:/elsewhere": "rust" } }"#);
    assert!(at.node(&game, &call).output().unwrap().status.success());
    assert_eq!(events(&at).len(), 3, "another project's switch");
}

#[test]
fn a_crate_compiled_with_a_flag_of_its_own_says_nothing_of_the_other_builds() {
    let at = Fixture::new("rustc", 4);
    let game = at.game();
    let call = ["rustc", "--lib", "--profile", "check", "--", "--cfg", "wip_new"];
    assert!(at.rust(&game, &call).output().unwrap().status.success());
    at.write("game/src/lib.rs", &format!("{}\n#[cfg(wip_new)]\npub fn new() {{\n    missing()\n}}\n", support::GAME_LIB));
    let plain = cargo(&at, &game, &call).output().unwrap();
    let ours = at.rust(&game, &call).output().unwrap();
    assert_eq!((ours.status.code(), said(&ours)), (plain.status.code(), said(&plain)));
    assert!(said(&ours).contains("missing") && !ours.status.success());
    assert!(at.names_in("slots/failed-builds").is_empty() && at.names_in("slots/known-breaks").is_empty());
    let next = at.rust(&game, &["check", "--lib"]).output().unwrap();
    assert!(next.status.success(), "{}", said(&next));
    let commands: Vec<String> = at.log().iter().filter(|line| line["event"] == "end").map(|line| line["command"].as_str().unwrap().to_string()).collect();
    assert_eq!(commands.len(), 3, "{commands:?}");
    assert!(commands[0].starts_with("cargo rustc --lib"), "{commands:?}");
    assert!(at.holds().is_empty() && at.tickets().is_empty());
}

#[test]
fn a_tool_that_starts_cargo_holds_cores_for_what_it_compiles() {
    let at = Fixture::new("nextest", 4);
    let game = at.game();
    if find_real("cargo-nextest", &at.env, &kit_root(), &game).is_none() {
        println!("cargo-nextest is not installed here: nothing was run");
        return;
    }
    let mut run = Command::new(env!("CARGO_BIN_EXE_kit-build"));
    run.args(["--kit", &kit_root(), "--shim", "cargo-nextest", "nextest", "run", "--lib"]).current_dir(&game).env_clear().envs(at.env.iter());
    let ran = run.output().unwrap();
    assert!(ran.status.success() && said(&ran).contains("1 passed"), "{}", said(&ran));
    let log = at.log();
    assert!(log.iter().any(|line| line["event"] == "end" && line["command"].as_str().unwrap().starts_with("cargo-nextest nextest run")), "{log:?}");
    assert!(at.holds().is_empty() && at.tickets().is_empty());
}

#[test]
fn a_build_whose_slot_folder_cannot_be_used_does_not_run() {
    let at = Fixture::new("no-slots", 4);
    let game = at.game();
    let file = at.write("a-file", "");
    let ran = at.rust(&game, &["check"]).env("CLAUDE_KIT_BUILD_SLOT_DIR", &file).output().unwrap();
    assert!(ran.status.code() == Some(126) && String::from_utf8_lossy(&ran.stderr).contains("NOT BUILT"), "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(!std::path::Path::new(&at.path("game/target")).exists());
}

#[test]
fn a_failed_compile_is_noted_and_a_failed_test_is_not() {
    let at = Fixture::new("noted", 4);
    let game = at.game();
    let failed = at.rust(&game, &["test", "--lib", "--", "--include-ignored"]).output().unwrap();
    assert!(!failed.status.success());
    assert!(at.names_in("slots/failed-builds").is_empty(), "the crate compiled");
    at.write("game/src/lib.rs", "pub fn one() -> u32 {\n    \"one\"\n}\n");
    assert!(!at.rust(&game, &["check", "--lib"]).output().unwrap().status.success());
    assert_eq!(at.names_in("slots/failed-builds").len(), 1);
}

#[test]
fn a_changed_file_that_kept_its_old_time_is_compiled_again() {
    let at = Fixture::new("align", 4);
    let game = at.game();
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let write = |text: &str| {
        let path = at.write("game/src/lib.rs", text);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(old).unwrap();
    };
    write(support::GAME_LIB);
    let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(&game).env_clear().envs(at.env.iter()).output().unwrap().status.success());
    for checkout in [false, true] {
        if checkout {
            at.write("game/.gitignore", "target\n");
            git(&["init", "-q"]);
            git(&["add", "."]);
            git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one"]);
        }
        write(support::GAME_LIB);
        assert!(at.rust(&game, &["test", "--lib"]).output().unwrap().status.success());
        assert!(!said(&at.rust(&game, &["test", "--lib"]).output().unwrap()).contains("Compiling"), "nothing changed");
        write(&support::GAME_LIB.replace("    1\n}", "    3\n}"));
        let ran = at.rust(&game, &["test", "--lib"]).output().unwrap();
        assert!(said(&ran).contains("Compiling game") && !ran.status.success(), "checkout {checkout}: {}", said(&ran));
    }
}

#[test]
fn a_build_that_never_gets_cores_says_it_did_not_run() {
    let at = Fixture::new("queued", 4);
    let game = at.game();
    let marker = at.path("never-started");
    at.hold("other", 4, "D:/elsewhere");
    let ran = at.rust(&game, &["build"]).env("CLAUDE_KIT_BUILD_MAX_WAIT_S", "1").env("CLAUDE_KIT_RUN_QUEUED_FILE", &marker).output().unwrap();
    let text = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!(ran.status.code(), Some(75), "{text}");
    assert!(text.contains("queued for 4 cores (budget 4); waits up to 1 s for them") && text.contains("job the test"), "{text}");
    assert!(text.trim_end().ends_with("Any binary already there is the OLD one: do not run or measure it."), "{text}");
    assert!(std::path::Path::new(&marker).exists() && at.tickets().is_empty() && !std::path::Path::new(&at.path("game/target")).exists());
}

#[test]
fn every_test_that_starts_the_runner_has_a_slot_and_a_state_folder_of_its_own() {
    let starts = Regex::new(r"(?s)new URL\('[^']*build-run\.mjs'.*spawnSync\(process\.execPath, \[").unwrap();
    let mut read = 0;
    for folder in ["scripts/broker", "scripts/build-sweep"] {
        for entry in std::fs::read_dir(std::path::Path::new(&kit_root()).join(folder)).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = if name.ends_with(".test.mjs") { std::fs::read_to_string(entry.path()).unwrap() } else { continue };
            if starts.is_match(&text) {
                read += 1;
                assert!(text.contains("CLAUDE_KIT_REAP_STAMP_DIR"), "{name} would write to the machine's own build log");
                // One that only asks for a version, or is refused, takes no cores.
                assert!(name == "shim-path.test.mjs" || text.contains("CLAUDE_KIT_BUILD_SLOT_DIR"), "{name} would take the machine's own cores");
            }
        }
    }
    assert!(read > 0, "the pattern finds the tests");
}

mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation, QueryInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    };

    /// Counts every process a program starts, however short it lives.
    pub struct Count(HANDLE);

    impl Count {
        pub fn of(child: &Child) -> Count {
            // SAFETY: null attributes and name ask for an unnamed job; both handles are open. It lives until this process ends.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                assert!(!job.is_null() && AssignProcessToJobObject(job, child.as_raw_handle()) != 0);
                Count(job)
            }
        }

        pub fn total(&self) -> u32 {
            // SAFETY: the structure is plain numbers, and the pointer and size describe it.
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                let size = u32::try_from(size_of_val(&info)).unwrap();
                assert!(QueryInformationJobObject(self.0, JobObjectBasicAccountingInformation, std::ptr::from_mut(&mut info).cast(), size, std::ptr::null_mut()) != 0);
                info.TotalProcesses
            }
        }
    }
}

/// The programs a waiting runner starts in `seconds`, with the machine's own memory and process readings.
fn started_while_waiting(at: &Fixture, mut run: Command, seconds: u64) -> u32 {
    let mut child = run
        .env_remove("CLAUDE_KIT_GAME_RUNNING")
        .env_remove("CLAUDE_KIT_COMMIT_FREE_BYTES")
        .env("CLAUDE_KIT_BUILD_RUNNER", "node")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let count = job::Count::of(&child);
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    lines.find(|line| line.as_ref().unwrap().contains("waits for")).expect("it queues").unwrap();
    let before = count.total();
    std::thread::sleep(Duration::from_secs(seconds));
    let started = count.total() - before;
    assert!(child.try_wait().unwrap().is_none() && at.tickets().len() == 1, "it still waits");
    child.kill().unwrap();
    child.wait().unwrap();
    started
}

#[test]
fn sixty_seconds_of_waiting_start_no_program() {
    let (rust, node) = std::thread::scope(|scope| {
        let waits = |name: &'static str, run: fn(&Fixture, &str) -> Command| {
            scope.spawn(move || {
                let at = Fixture::new(name, 4);
                let game = at.game();
                at.hold("other", 4, "D:/elsewhere");
                started_while_waiting(&at, run(&at, &game), 60)
            })
        };
        let rust = waits("wait-rust", |at, game| at.rust(game, &["build"]));
        let node = waits("wait-node", |at, game| at.node(game, &["build"]));
        (rust.join().unwrap(), node.join().unwrap())
    });
    println!("programs started in 60 s of waiting: Rust runner {rust}, Node runner {node}");
    assert_eq!(rust, 0);
}

#[test]
fn a_build_inside_a_build_and_a_call_that_compiles_nothing_take_no_cores() {
    let at = Fixture::new("nested", 4);
    let game = at.game();
    at.hold("other", 4, "D:/elsewhere");
    assert!(at.rust(&game, &["check"]).env("CLAUDE_KIT_BUILD_HELD", "1").output().unwrap().status.success());
    assert!(printed(&at.rust(&game, &["--version"]).output().unwrap()).starts_with("cargo "));
}
