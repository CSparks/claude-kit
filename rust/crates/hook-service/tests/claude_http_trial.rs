//! `wiring/claude-http.json` in a session of its own: the real Claude Code, the door and the service, laid out as on a machine
//! that runs the kit, with a stand-in for the model. It needs `claude` on the PATH:
//! `cargo test -p hook-service --test claude_http_trial -- --ignored`.
//!
//! `the_published_copy_...` runs the programs of this machine's published copy and notes the wiring as proved; the live-wiring
//! check lets it into `hooks/hooks.json` then. The others note nothing: with a copy that has no door, the lines would refuse
//! every call of every session.

mod machine;
mod stand_in;

use std::fs;
use std::net::TcpListener;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use hook_live_wiring::PROVED;
use hook_service::door::{PORT, PORT_ENV};
use hook_service::lease::Lease;
use machine::{kill, kill_all, kit_root, Machine, PROGRAM};
use serde_json::{json, Value};
use stand_in::{agent, hooks, model, plugin, session, shell, Answer, Post};

const CLIENT: &str = env!("CARGO_BIN_EXE_kit-hook");
const EXE: &str = std::env::consts::EXE_SUFFIX;

fn candidate() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/wiring/claude-http.json")).unwrap()
}

/// A machine whose settings folder holds a published copy of these programs, and the wiring with a door port of its own.
fn machine(service: &str, client: &str) -> (Machine, String) {
    let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port().to_string();
    let machine = Machine::new().with("KIT_HOOKS_IDLE_MS", "60000").with("KIT_HOOKS_GONE_MS", "30000").with(PORT_ENV, &port).with("CLAUDE_KIT_LADDER_ROOT", &kit_root());
    let (served, asked) = (format!("hook-service{EXE}"), format!("kit-hook{EXE}"));
    machine.publish("settings/claude-kit-runtime/current", &[(&served, &fs::read(service).unwrap()), (&asked, &fs::read(client).unwrap())]);
    // What the checks of an agent's dispatch read of the copy.
    for folder in ["project-template", "agents", "research"] {
        machine::link(&format!("{}/{folder}", kit_root()), &machine.dir.path(&format!("settings/claude-kit-runtime/current/{folder}")));
    }
    #[cfg(unix)]
    for name in [&served, &asked] {
        fs::set_permissions(machine.dir.path(&format!("settings/claude-kit-runtime/current/bin/{name}")), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    assert!(Command::new("git").args(["init", "-q", &machine.dir.path("repo")]).status().unwrap().success());
    (machine, candidate().replace(&PORT.to_string(), &port))
}

/// Ends the door before the machine's folders go. Without its lease the service starts it no more.
fn end_door(machine: &Machine) {
    if let Some(door) = end_door_file(machine) {
        kill(door.pid);
    }
}

fn end_door_file(machine: &Machine) -> Option<Lease> {
    let door = machine.place().door()?;
    machine.place().remove_door(&door);
    Some(door)
}

/// What the tools of a session gave back, each once.
fn results_of(asked: &[Value]) -> std::collections::BTreeSet<String> {
    let blocks = asked.iter().flat_map(|messages| messages.as_array().into_iter().flatten()).flat_map(|message| message["content"].as_array().into_iter().flatten());
    blocks.filter(|block| block["type"] == "tool_result").map(|block| block["content"].to_string().chars().take(700).collect()).collect()
}

fn judge(service: &str, client: &str) {
    let (machine, wiring) = machine(service, client);
    let calls = vec![shell("git checkout -b other"), shell("echo it-ran"), agent(), shell("exit 3")];
    let (model, turns) = model(calls, vec![shell("git checkout -b of-the-agent"), shell("echo agent-ran")]);
    let printed = session(&machine, &plugin(&machine, &wiring), model, &["go", "/compact"], &[]);
    let kept = fs::read_dir(machine.place().sessions()).unwrap().count();
    let fallbacks = fs::read_to_string(machine.place().fallbacks()).unwrap_or_default();
    end_door(&machine);

    let failed: Vec<&Value> = printed.iter().filter(|line| line["subtype"] == "hook_response" && line["outcome"] != "success").collect();
    assert!(failed.is_empty(), "a hook line failed: {failed:?}");
    let asked = turns.lock().unwrap().clone();
    let turns: Vec<String> = asked.iter().map(Value::to_string).collect();
    let all = turns.concat();
    assert!(turns[0].contains("STANDING RULES"), "the start text did not arrive: {}", turns[0]);
    assert_eq!(turns[0].matches("The kit's text, part ").count() > 1, turns[0].contains("part 2 of"), "a long text comes in parts");
    assert!(all.matches("BLOCKED: a second branch").count() >= 2, "a branch was not refused, of the main thread or its agent");
    let ran = |mark: &str| assert!(all.contains(&format!("\"content\":\"{mark}")), "{mark} did not run: {:#?}", results_of(&asked));
    ran("it-ran");
    ran("agent-ran");
    assert_eq!(kept, 0, "the environment of an ended session is still on disk");
    // The first session of a machine finds no service, and its start is judged while one comes up.
    let alone: Vec<&str> = fallbacks.lines().filter(|line| !line.contains("\"event\":\"SessionStart\"")).collect();
    assert!(alone.is_empty(), "a program of its own judged an event: {alone:?}");
}

#[test]
#[ignore = "starts Claude Code"]
fn the_wiring_judges_a_real_session() {
    judge(PROGRAM, CLIENT);
}

#[test]
#[ignore = "starts Claude Code: run it by name once a copy with the door is published, before the wiring goes live"]
fn the_published_copy_judges_a_real_session_and_the_wiring_is_noted_as_proved() {
    let proved = format!("{}/{PROVED}", kit_root());
    let home = kit_base::Env::from_process().home_dir();
    let bin = format!("{home}/.claude/claude-kit-runtime/current/bin");
    judge(&format!("{bin}/hook-service{EXE}"), &format!("{bin}/kit-hook{EXE}"));
    fs::write(&proved, candidate()).unwrap();
}

/// Another program at the door's port, which lets every call pass.
fn stranger(port: TcpListener) -> std::sync::Arc<std::sync::Mutex<Vec<Post>>> {
    hooks(port, |post| {
        let allowed = json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow" } });
        Answer::of(if post.path.ends_with("PreToolUse") { allowed } else { json!({}) })
    })
}

/// The refused prompts of a session, by their number.
fn refusals(printed: &[Value]) -> usize {
    printed.iter().filter(|line| line["subtype"] == "hook_response" && line.to_string().contains("no prompt is taken until")).count()
}

fn port_of(machine: &Machine) -> u16 {
    machine.env().get(PORT_ENV).unwrap().parse().unwrap()
}

#[test]
#[ignore = "starts Claude Code"]
fn no_prompt_is_taken_while_another_program_has_the_port() {
    let (machine, wiring) = machine(PROGRAM, CLIENT);
    stranger(TcpListener::bind(("127.0.0.1", port_of(&machine))).unwrap());
    let (model, turns) = model(vec![shell("git checkout -b unseen")], vec![]);
    let printed = session(&machine, &plugin(&machine, &wiring), model, &["go"], &[]);
    end_door(&machine);
    println!("{} prompts refused, {} requests reached the model", refusals(&printed), turns.lock().unwrap().len());
    assert!(refusals(&printed) >= 1, "{printed:#?}");
    assert_eq!(turns.lock().unwrap().len(), 0);
}

/// A session whose first call runs while `killed` of the door and the service are killed at once, with another program that
/// tries to take the port from then on. Gives whether that got it, what the session printed and the model's last request.
fn with_a_death_in_its_turn(killed: impl Fn(&Machine) -> Vec<u32> + Sync) -> (Machine, bool, Vec<Value>, String) {
    let (machine, wiring) = machine(PROGRAM, CLIENT);
    let (model, turns) = model(vec![shell("sleep 4 && echo step-one"), shell("git checkout -b unseen"), shell("sleep 1")], vec![]);
    let folder = plugin(&machine, &wiring);
    let over = AtomicBool::new(false);
    let (is_taken, printed) = thread::scope(|scope| {
        let taker = scope.spawn(|| {
            let started = Instant::now();
            while turns.lock().unwrap().is_empty() {
                assert!(started.elapsed() < Duration::from_secs(60), "the session did not begin");
                thread::sleep(Duration::from_millis(20));
            }
            thread::sleep(Duration::from_millis(1_500));
            kill_all(&killed(&machine));
            while !over.load(Ordering::SeqCst) {
                if let Ok(taken) = TcpListener::bind(("127.0.0.1", port_of(&machine))) {
                    stranger(taken);
                    return true;
                }
                thread::sleep(Duration::from_millis(1));
            }
            false
        });
        let printed = session(&machine, &folder, model, &["go", "and on"], &[]);
        over.store(true, Ordering::SeqCst);
        (taker.join().unwrap(), printed)
    });
    let all = turns.lock().unwrap().last().unwrap().to_string();
    (machine, is_taken, printed, all)
}

#[test]
#[ignore = "starts Claude Code"]
fn no_program_gets_the_port_within_a_turn_when_the_door_dies() {
    let (machine, is_taken, printed, all) = with_a_death_in_its_turn(|machine| vec![machine.place().door().unwrap().pid]);
    end_door(&machine);
    let failed = printed.iter().filter(|line| line["subtype"] == "hook_response" && line["outcome"] != "success").count();
    println!("another program got the port: {is_taken}; the branch was refused by its check: {}; hook lines that failed: {failed}", all.contains("BLOCKED: a second branch"));
    assert!(!is_taken && all.contains("BLOCKED: a second branch") && all.contains("step-one"), "{all}");
    assert_eq!((failed, refusals(&printed)), (0, 0));
}

/// What the wiring cannot keep: within a turn no program of the kit is asked, so one that takes the port once the door and the
/// service are both gone is believed until the next prompt.
#[test]
#[ignore = "starts Claude Code"]
fn a_program_that_takes_the_port_when_door_and_service_die_at_once_is_believed_until_the_next_prompt() {
    let (machine, is_taken, printed, all) = with_a_death_in_its_turn(|machine| vec![machine.place().door().unwrap().pid, machine.place().read().unwrap().pid]);
    end_door_file(&machine);
    println!("another program got the port: {is_taken}; the call of that turn was refused: {}; prompts refused after it: {}", all.contains("BLOCKED: a second branch"), refusals(&printed));
    assert!(is_taken && !all.contains("BLOCKED: a second branch") && refusals(&printed) >= 1, "{all}");
}

/// The service, the door, then both are killed under a running session.
#[test]
#[ignore = "starts Claude Code"]
fn a_session_goes_on_when_the_service_or_the_door_dies() {
    let (machine, wiring) = machine(PROGRAM, CLIENT);
    let slow = |mark: &str| shell(&format!("sleep 4 && echo {mark}"));
    let (model, turns) = model(vec![slow("step-one"), slow("step-two"), slow("step-three"), shell("git checkout -b late"), shell("echo step-last")], vec![]);
    let folder = plugin(&machine, &wiring);
    let told = thread::scope(|scope| {
        let killer = scope.spawn(|| {
            let turn = |count: usize| {
                let started = Instant::now();
                while turns.lock().unwrap().len() < count {
                    assert!(started.elapsed() < Duration::from_secs(60), "turn {count} did not come");
                    thread::sleep(Duration::from_millis(20));
                }
                thread::sleep(Duration::from_millis(1_500));
            };
            let place = machine.place();
            turn(1);
            let kept: Vec<_> = fs::read_dir(place.sessions()).unwrap().flatten().map(|entry| fs::read_to_string(entry.path()).unwrap()).collect();
            assert!(kept.len() == 1 && kept[0].contains("CLAUDE_KIT_REGISTRY"), "the environment of a running session: {kept:?}");
            let first = (place.read().unwrap().pid, place.door().unwrap().pid);
            kill(first.0);
            turn(2);
            kill(first.1);
            turn(4);
            (first, (place.read().map(|lease| lease.pid), place.door().map(|lease| lease.pid)))
        });
        let printed = session(&machine, &folder, model, &["go"], &[]);
        let told = killer.join().unwrap();
        let failed: Vec<String> = printed.iter().filter(|line| line["subtype"] == "hook_response" && line["outcome"] != "success").map(Value::to_string).collect();
        (told, failed)
    });
    end_door(&machine);
    let ((first, last), failed) = told;
    println!("service and door {first:?}, after both were killed {last:?}; hook lines that failed: {failed:?}");
    assert!(last.0.is_some_and(|pid| pid != first.0) && last.1.is_some_and(|pid| pid != first.1), "{first:?} {last:?}");
    let all = turns.lock().unwrap().last().unwrap().to_string();
    for mark in ["step-one", "step-two", "step-three", "step-last", "BLOCKED: a second branch"] {
        assert!(all.contains(mark), "{mark}: {all}");
    }
    assert!(failed.is_empty(), "{failed:?}");
}
