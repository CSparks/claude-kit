//! One service put in the place of another while sessions ask: by the published kit, by command, forward and back, and with a
//! new one that cannot serve. A test runs six services at most, one after the other; the program starts no more than five a
//! minute, and one whose folder is gone ends by itself.

mod machine;

use std::fs;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use hook_service::http::{self, TOKEN_HEADER};
use hook_service::lease::Lease;
use hook_service::proof::{self, NONCE_HEADER};
use kit_base::published_link::point_at;
use kit_base::Clock;
use kit_store::command::Call;
use machine::{ask, link, Machine, PROGRAM, UNLABELLED, WAIT};
use serde_json::{json, Value};

const EXE: &str = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
/// Longer than any test: only the command swaps.
const NEVER: &str = "600000";
const LEAVING: u16 = 503;

fn publish(machine: &Machine, name: &str, program: Option<&[u8]>) -> String {
    let programs: Vec<(&str, &[u8])> = program.map(|bytes| (EXE, bytes)).into_iter().collect();
    machine.publish(&format!("runtime/{name}"), &programs)
}

fn built() -> Vec<u8> {
    fs::read(PROGRAM).unwrap()
}

fn serve(machine: &mut Machine, root: &str) -> Lease {
    let mut command = Command::new(format!("{root}/bin/{EXE}"));
    command.args(["--root", root]).env_clear().envs(machine.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    machine.children.push(command.spawn().unwrap());
    machine.wait_for(|place| place.live())
}

fn restart(machine: &Machine, root: &str, more: &[(&str, &str)]) -> Output {
    machine.command(root).arg("--restart").envs(more.iter().copied()).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap()
}

fn judges(machine: &Machine, lease: &Lease) -> bool {
    ask(lease, "PreToolUse", &machine.body("s1", UNLABELLED)).is_ok_and(|(status, answer)| status == 200 && answer["status"] == 2)
}

fn notice(machine: &Machine) -> String {
    let lease: Value = serde_json::from_slice(&fs::read(machine.dir.path("lease/service.json")).unwrap()).unwrap();
    lease["notice"].as_str().unwrap_or("").to_string()
}

#[test]
fn a_newer_published_kit_takes_over_and_the_old_one_ends_the_calls_it_began() {
    let mut machine = Machine::new().with("KIT_HOOKS_LINGER_MS", "3000");
    let old = publish(&machine, "aaa1111", Some(&built()));
    let new = publish(&machine, "bbb2222", Some(&built()));
    let first = serve(&mut machine, &old);
    point_at(&new).unwrap();
    let second = machine.wait_for(|place| place.read().filter(|lease| lease.pid != first.pid));
    assert!(second.root.ends_with("bbb2222") && judges(&machine, &second), "{second:?}");
    assert!(judges(&machine, &first), "the old one still answers");
    assert!(machine.children[0].wait().unwrap().success(), "then it ends");
    assert_eq!(machine.place().read(), Some(second), "and leaves the lease alone");
}

/// A publish starts the service by way of `current`, which leads to another copy by the time the next one is published.
#[test]
fn a_service_started_through_the_link_to_the_published_kit_hands_over_to_the_next_copy() {
    let mut machine = Machine::new();
    let old = publish(&machine, "aaa1111", Some(&built()));
    let current = machine.dir.path("runtime/current");
    link(&old, &current);
    let mut command = Command::new(format!("{current}/bin/{EXE}"));
    command.args(["--root", &old]).env_clear().envs(machine.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    machine.children.push(command.spawn().unwrap());
    let first = machine.wait_for(|place| place.live());

    // A copy that holds no service is still told to every session.
    point_at(&publish(&machine, "ccc3333", None)).unwrap();
    machine.wait_for(|_| notice(&machine).contains("ccc3333 did not take over: it holds no hook service").then_some(()));

    point_at(&publish(&machine, "bbb2222", Some(&built()))).unwrap();
    let second = machine.wait_for(|place| place.live().filter(|lease| lease.pid != first.pid));
    assert!(second.root.ends_with("bbb2222") && judges(&machine, &second), "{second:?}");
    assert_eq!(notice(&machine), "");
}

#[test]
fn a_publish_that_restarts_the_service_itself_leaves_no_notice() {
    let mut machine = Machine::new();
    let old = publish(&machine, "aaa1111", Some(&built()));
    let new = publish(&machine, "bbb2222", Some(&built()));
    let current = machine.dir.path("runtime/current");
    link(&old, &current);
    let mut command = Command::new(format!("{current}/bin/{EXE}"));
    command.args(["--root", &old]).env_clear().envs(machine.env().iter()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    machine.children.push(command.spawn().unwrap());
    machine.wait_for(|place| place.live());

    point_at(&new).unwrap();
    let done = restart(&machine, &new, &[]);
    assert!(done.status.success(), "{done:?}");
    // The old one ends once it has seen it, whatever its own check was about to do.
    assert!(machine.children[0].wait().unwrap().success());
    let now = machine.place().live().expect("it answers");
    assert!(now.root.ends_with("bbb2222") && judges(&machine, &now), "{now:?}");
    assert_eq!(notice(&machine), "");
}

#[test]
fn a_running_service_puts_back_the_link_to_the_published_kit_that_is_gone() {
    let mut machine = Machine::new();
    let root = publish(&machine, "abc1234", Some(&built()));
    let current = machine.dir.path("runtime/current");
    link(&root, &current);
    serve(&mut machine, &root);
    if cfg!(windows) { fs::remove_dir(&current) } else { fs::remove_file(&current) }.unwrap();
    let program = format!("{current}/bin/{EXE}");
    machine.wait_for(|_| fs::exists(&program).unwrap().then_some(()));
}

#[test]
fn the_restart_command_swaps_at_once_forward_and_back() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let old = publish(&machine, "aaa1111", Some(&built()));
    let new = publish(&machine, "bbb2222", Some(&built()));
    let mut before = serve(&mut machine, &old);
    for (root, name) in [(&new, "bbb2222"), (&old, "aaa1111"), (&old, "aaa1111")] {
        let done = restart(&machine, root, &[]);
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        assert!(done.status.success() && said.starts_with(&format!("the hook service of {name} answers")), "{done:?}");
        let now = machine.place().live().expect("it answers when the command ends");
        assert!(now.root.ends_with(name) && now.pid != before.pid && judges(&machine, &now));
        before = now;
    }
    assert!(machine.children[0].wait().unwrap().success());
}

/// The publisher itself moves `current` and tells the service, which has to outlive it.
#[test]
fn a_step_back_of_the_publisher_hands_over_and_the_service_it_started_stays() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let old = publish(&machine, "aaa1111", Some(&built()));
    publish(&machine, "bbb2222", Some(&built()));
    point_at(&old).unwrap();
    machine.dir.write("runtime/previous", "bbb2222\n");
    let mut before = serve(&mut machine, &old);
    let mut env = machine.env();
    env.set("CLAUDE_KIT_RUNTIME", &machine.dir.path("runtime"));
    env.set("npm_lifecycle_event", "publish:back");
    let mut ran = Vec::new();
    for name in ["bbb2222", "aaa1111", "bbb2222"] {
        let done = kit_publish::run(&Call::new(vec!["--back".into()], machine.dir.path("repo"), env.clone(), String::new(), Clock::system().now_ms)).unwrap();
        assert!(done.code == 0 && done.stdout.starts_with(&format!("runtime: back to {name} -> ")), "{done:?}");
        assert!(done.stdout.contains(&format!("\nthe hook service of {name} answers")), "{done:?}");
        let now = machine.place().live().expect("it answers when the publisher ends");
        // Through the link and through the copy's own name it is one service.
        assert!(now.pid != before.pid && judges(&machine, &now), "{now:?}");
        ran.push(now.clone());
        before = now;
    }
    assert!(machine.children[0].wait().unwrap().success(), "the first one ends");
    thread::sleep(Duration::from_secs(1));
    assert!(machine.place().live() == ran.pop() && judges(&machine, &before));
}

#[test]
fn a_new_one_that_cannot_serve_leaves_the_old_one_in_place_and_every_session_can_read_why() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let old = publish(&machine, "aaa1111", Some(&built()));
    let first = serve(&mut machine, &old);
    let good = publish(&machine, "bbb2222", Some(&built()));
    let broken = publish(&machine, "ccc3333", Some(b"no program"));
    let folder = machine.dir.path("a-folder");
    fs::create_dir_all(&folder).unwrap();
    let refused = |root: &str, more: &[(&str, &str)], why: &str| {
        let done = restart(&machine, root, more);
        let said = String::from_utf8_lossy(&done.stderr).into_owned();
        assert!(!done.status.success() && said.contains(why) && said.contains("aaa1111 answers"), "{why}: {done:?}");
        assert_eq!(machine.place().live(), Some(first.clone()));
        assert!(judges(&machine, &first) && notice(&machine).contains(why), "{}", notice(&machine));
    };
    refused(&broken, &[], "its program did not start");
    refused(&good, &[("CLAUDE_KIT_DB", &folder)], "database");
    machine.dir.write("lease/starting.lock", "");
    refused(&good, &[("KIT_HOOKS_SWAP_MS", "4000")], "it did not answer within 4 s");
    fs::remove_file(machine.dir.path("lease/starting.lock")).unwrap();
    assert!(restart(&machine, &good, &[]).status.success(), "a later good one takes over");
    assert_eq!(notice(&machine), "");
}

/// As after a restart of the PC: no service runs, and the sessions start the copy that is published now. A folder in the place of
/// the database has every self-check fail. At most four programs, one after the other.
#[test]
fn a_copy_that_cannot_prove_itself_serves_by_no_way_and_the_last_good_one_does() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let folder = machine.dir.path("a-folder");
    fs::create_dir_all(&folder).unwrap();
    let [good, bad] = ["aaa1111", "ccc3333"].map(|name| publish(&machine, name, Some(&built())));
    let said = machine.dir.path("said.txt");
    let start = |machine: &Machine, root: &str| {
        let mut command = Command::new(format!("{root}/bin/{EXE}"));
        command.args(["--root", root]).env_clear().envs(machine.env().iter()).env("CLAUDE_KIT_DB", &folder);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(fs::File::create(&said).unwrap()).status().unwrap()
    };
    assert!(!start(&machine, &bad).success() && machine.place().read().is_none(), "no other copy is there: none serves");
    assert!(fs::read_to_string(&said).unwrap().contains("database"));
    fs::remove_file(machine.dir.path("lease/refused.json")).unwrap();
    serve(&mut machine, &good);
    machine.children[0].kill().unwrap();
    machine.children[0].wait().unwrap();
    assert!(start(&machine, &bad).success(), "{}", fs::read_to_string(&said).unwrap());
    let now = machine.wait_for(|place| place.live());
    assert!(now.root.ends_with("aaa1111") && judges(&machine, &now), "{now:?}");
    assert!(notice(&machine).contains("ccc3333 did not take over") && notice(&machine).contains("database"), "{}", notice(&machine));
}

#[test]
fn a_published_copy_that_failed_is_not_tried_again_in_a_loop() {
    let mut machine = Machine::new();
    let old = publish(&machine, "aaa1111", Some(&built()));
    let first = serve(&mut machine, &old);
    point_at(&publish(&machine, "ccc3333", None)).unwrap();
    let refusal = machine.dir.path("lease/refused.json");
    let written = machine.wait_for(|_| fs::metadata(&refusal).ok()?.modified().ok());
    machine.wait_for(|_| notice(&machine).contains("it holds no hook service").then_some(()));
    thread::sleep(Duration::from_secs(3));
    assert_eq!(fs::metadata(&refusal).unwrap().modified().unwrap(), written, "one try for many looks");
    assert_eq!(machine.place().live(), Some(first));
}

/// Asks `path` of a service, which may be leaving: the status alone.
fn status_of(lease: &Lease, method: &str, path: &str, token: &str) -> u16 {
    let nonce = proof::random().unwrap();
    http::send(lease.port, method, path, &[(NONCE_HEADER, &nonce), (TOKEN_HEADER, token)], "", WAIT).unwrap().0
}

/// Two edits wait for another writer's build in a service that is replaced, and that leaves long before the build ends. One
/// client says nothing more, as each did before the stop request; the other tells that its turn was stopped.
#[test]
fn a_replaced_service_keeps_a_waiting_edit_to_its_end() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let [old, new] = ["aaa1111", "bbb2222"].map(|name| publish(&machine, name, Some(&built())));
    let first = serve(&mut machine, &old);
    let repo = machine.dir.path("repo");
    assert!(Command::new("git").args(["init", "-q"]).arg(&repo).status().unwrap().success());
    machine.dir.write("repo/Cargo.toml", "[package]\nname = \"game\"\n");
    machine.dir.write("repo/src/lib.rs", "pub mod one;\npub mod two;\n");
    let files = ["one", "two"].map(|name| machine.dir.write(&format!("repo/src/{name}.rs"), "pub fn x() {}\n"));
    let host = String::from_utf8(Command::new("hostname").output().unwrap().stdout).unwrap();
    let build = json!({ "host": host.trim(), "pid": std::process::id(), "writer": "o|x", "by": "another", "scope": [repo], "ts": "2026-01-02T03:04:00.000Z", "cwd": repo, "label": "cargo test" });
    let hold = machine.dir.write("slots/slot-000", &build.to_string());
    let edit = |id: &str, file: &str| {
        let input = json!({ "file_path": file, "old_string": "x()", "new_string": "y()" });
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_use_id": id, "session_id": "s1", "agent_id": id, "tool_input": input });
        let mut env = machine.session("s1");
        for (name, folder) in [("CLAUDE_KIT_BUILD_SLOT_DIR", "slots"), ("CLAUDE_KIT_HOLDERS_DIR", "holders")] {
            env[name] = json!(machine.dir.path(folder));
        }
        ask(&first, "PreToolUse", &json!({ "payload": payload, "env": env, "cwd": repo }).to_string()).unwrap().1
    };
    let told = |event: &str| {
        let files = fs::read_dir(machine.dir.path("s1/reap/build-log")).into_iter().flatten().flatten();
        let text: String = files.map(|file| fs::read_to_string(file.path()).unwrap()).collect();
        let lines = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).filter(|line| line["event"] == event);
        lines.map(|line| (line["agent"].as_str().unwrap().to_string(), line["outcome"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>()
    };
    let is_open = || std::net::TcpStream::connect(("127.0.0.1", first.port)).is_ok();
    thread::scope(|scope| {
        let (landing, stopped) = (scope.spawn(|| edit("lands", &files[0])), scope.spawn(|| edit("stops", &files[1])));
        machine.wait_for(|_| (told("start").len() == 2).then_some(()));
        assert!(restart(&machine, &new, &[]).status.success());
        machine.wait_for(|_| (status_of(&first, "GET", "/health", &first.token) == LEAVING).then_some(()));
        assert!(first.is_proved() && !first.answers(), "it proves itself, so a stop may be sent to it, and takes no event");
        assert_eq!(status_of(&first, "POST", "/cancel/lands", "wrong"), 403);
        assert_eq!(status_of(&first, "POST", "/cancel/stops", &first.token), 200, "a service that leaves still hears of a stop");
        let answer = stopped.join().unwrap();
        assert!(answer["status"] == 2 && answer["stderr"].as_str().unwrap().contains("the turn was stopped"), "{answer}");
        assert_eq!(told("end"), [("stops".to_string(), "stopped".to_string())]);
        assert!(!landing.is_finished() && is_open(), "the old one stays for the other edit");
        fs::remove_file(&hold).unwrap();
        let answer = landing.join().unwrap();
        assert_eq!(answer["status"], 0, "{answer}");
    });
    assert_eq!(told("end")[1], ("lands".to_string(), "landed".to_string()));
    assert!(machine.children[0].wait().unwrap().success(), "then it ends");
}

#[test]
fn two_swaps_at_once_end_with_one_service() {
    let mut machine = Machine::new().with("KIT_HOOKS_CHECK_MS", NEVER);
    let old = publish(&machine, "aaa1111", Some(&built()));
    let roots = ["bbb2222", "ccc3333"].map(|name| publish(&machine, name, Some(&built())));
    serve(&mut machine, &old);
    let done = thread::scope(|scope| roots.each_ref().map(|root| scope.spawn(|| restart(&machine, root, &[]))).map(|one| one.join().unwrap()));
    assert!(done.iter().all(|done| done.status.success()), "{done:?}");
    let last = machine.place().live().expect("one answers");
    assert!(roots.iter().any(|root| last.root == *root || last.root.ends_with(&root[root.len() - 7..])) && judges(&machine, &last));
    assert!(machine.children[0].wait().unwrap().success());
}

#[test]
fn a_program_of_its_own_answers_an_event_and_starts_a_service_when_told_to() {
    let machine = Machine::new();
    let root = machine::kit_root();
    let request = |start: bool| {
        let mut request: Value = serde_json::from_str(&machine.body("s1", UNLABELLED)).unwrap();
        request["why"] = json!("nobody there");
        request["start"] = json!(start);
        machine.dir.write("request.json", &request.to_string());
        let input = fs::File::open(machine.dir.path("request.json")).unwrap();
        let done = machine.command(&root).arg("--answer").stdin(input).stdout(Stdio::piped()).output().unwrap();
        serde_json::from_slice::<Value>(&done.stdout).unwrap()
    };
    assert_eq!(request(false)["status"], 2);
    assert_eq!(machine.place().read(), None);
    let started = Instant::now();
    assert_eq!(request(true)["status"], 2);
    let answered = started.elapsed();
    let lease = machine.wait_for(|place| place.live());
    assert!(judges(&machine, &lease), "answered after {answered:?}");
    let kept = fs::read_to_string(machine.place().fallbacks()).unwrap();
    assert!(kept.lines().count() == 2 && kept.contains("\"why\":\"nobody there\""), "{kept}");
}
