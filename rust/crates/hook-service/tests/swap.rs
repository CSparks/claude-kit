//! One service put in the place of another while sessions ask: by the published kit, by command, forward and back, and with a
//! new one that cannot serve. A test runs six services at most, one after the other; the program starts no more than five a
//! minute, and one whose folder is gone ends by itself.

mod machine;

use std::fs;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use hook_service::current::point_at;
use hook_service::lease::Lease;
use machine::{ask, link, Machine, PROGRAM, UNLABELLED};
use serde_json::{json, Value};

const EXE: &str = if cfg!(windows) { "hook-service.exe" } else { "hook-service" };
/// Longer than any test: only the command swaps.
const NEVER: &str = "600000";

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
    let start = |machine: &Machine, root: &str| {
        let mut command = Command::new(format!("{root}/bin/{EXE}"));
        command.args(["--root", root]).env_clear().envs(machine.env().iter()).env("CLAUDE_KIT_DB", &folder);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap()
    };
    assert!(!start(&machine, &bad).success() && machine.place().read().is_none(), "no other copy is there: none serves");
    fs::remove_file(machine.dir.path("lease/refused.json")).unwrap();
    serve(&mut machine, &good);
    machine.children[0].kill().unwrap();
    machine.children[0].wait().unwrap();
    assert!(start(&machine, &bad).success());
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
