//! The page's port while another program has it: the kit's own old server is retired, every other program is left alone and
//! named. A copy of this program stands in for each of them, on a port and in a home of its own.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ExitCode, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use hook_core::testing::TempDir;
use hook_reply_rules::asked_page::{server_lease, wait_file, PageWait};
use hook_service::page_port::{waiting, PagePort, Waits};
use kit_base::Env;
use serde_json::{json, Value};

const ROLE: &str = "TEST_ROLE";
const PORT: &str = "TEST_PORT";
/// The kit folder the stand-in says it serves.
const SAYS: &str = "TEST_SAYS";
const LIVES: Duration = Duration::from_secs(60);
const LEAVES_AFTER: Duration = Duration::from_millis(600);
const LOOK: Duration = Duration::from_millis(20);
const HANGS: Duration = Duration::from_secs(30);
/// More than one look may take beside a program that never answers.
const SLOW_LOOK: Duration = Duration::from_secs(3);
const SHORT: Waits =
    Waits { handover: Duration::from_millis(50), again: Duration::from_millis(50), by_itself: Duration::from_secs(4), asked: Duration::from_secs(5) };

fn stand_in(role: &str) {
    let listener = TcpListener::bind(("127.0.0.1", std::env::var(PORT).unwrap().parse().unwrap())).unwrap();
    let own = std::process::id();
    let pid = if role == "foreign-pid" { own + 1 } else { own };
    let answer = json!({ "data": { "service": "claude-kit-web", "pid": pid, "root": std::env::var(SAYS).unwrap() } }).to_string();
    let is_silent = role == "silent";
    thread::spawn(move || {
        let mut held = Vec::new();
        for mut stream in listener.incoming().flatten() {
            if is_silent {
                held.push(stream);
                continue;
            }
            for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                if line.is_ok_and(|line| line.is_empty()) {
                    break;
                }
            }
            let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    thread::sleep(if role == "leaves" { LEAVES_AFTER } else { LIVES });
}

struct Place {
    dir: TempDir,
    env: Env,
    port: u16,
    started: Vec<Child>,
}

impl Drop for Place {
    fn drop(&mut self) {
        for child in &mut self.started {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Place {
    fn new(label: &str) -> Place {
        let dir = TempDir::new(label);
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        let mut env = Env::from_process();
        for (name, value) in [
            ("KIT_SERVER_PORT", port.to_string()),
            ("CLAUDE_HOME", dir.path("home")),
            ("CLAUDE_KIT_RUNTIME", dir.path("runtime")),
            ("CLAUDE_KIT_REGISTRY", dir.path("registry.json")),
            ("CLAUDE_KIT_DB", dir.path("db/kit.sqlite")),
            ("CLAUDE_KIT_HOOK_SERVICE_DIR", dir.path("lease")),
        ] {
            env.set(name, &value);
        }
        dir.write("registry.json", "{}\n");
        dir.write("runtime/bbb2222/web-page/index.html", "<!doctype html>");
        for kit in ["my kit", "runtime/aaa1111"] {
            dir.write(&format!("{kit}/package.json"), r#"{ "name": "claude-kit" }"#);
            dir.write(&format!("{kit}/server/index.mjs"), "");
        }
        Place { dir, env, port, started: Vec::new() }
    }

    /// Starts a stand-in named `program` with `script` as its argument, and waits until it has the port.
    fn start(&mut self, role: &str, program: &str, script: &str, says: &str) -> u32 {
        let exe = self.dir.path(&format!("bin/{program}{}", std::env::consts::EXE_SUFFIX));
        fs::create_dir_all(self.dir.path("bin")).unwrap();
        if !fs::exists(&exe).unwrap() {
            fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        }
        let mut command = kit_base::start::hidden(&exe);
        command.arg(script).env(ROLE, role).env(PORT, self.port.to_string()).env(SAYS, says).stdin(Stdio::null()).stdout(Stdio::null());
        self.started.push(command.spawn().unwrap());
        let since = Instant::now();
        while TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            assert!(since.elapsed() < HANGS, "the stand-in never listened");
            thread::sleep(LOOK);
        }
        self.started.last().unwrap().id()
    }

    fn old_server(&mut self, role: &str, kit: &str) -> u32 {
        let root = self.dir.path(kit);
        self.start(role, "node", &format!("{root}/server/index.mjs"), &root)
    }

    fn page(&self) -> PagePort {
        PagePort::with(&self.env, &self.dir.path("runtime/bbb2222"), SHORT).expect("the copy has a page")
    }

    fn has_page(&self) -> bool {
        let lease = fs::read_to_string(server_lease(&self.env)).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
        lease.is_some_and(|lease| lease["pid"] == std::process::id() && lease["port"] == self.port)
    }

    fn look_until(&self, page: &mut PagePort, what: &str, is_so: impl Fn() -> bool) {
        let since = Instant::now();
        while !is_so() {
            assert!(since.elapsed() < HANGS, "never: {what}; the note: {:?}", PageWait::read(&self.env));
            page.look();
            thread::sleep(LOOK);
        }
    }

    fn is_alive(&mut self) -> bool {
        self.started.last_mut().unwrap().try_wait().unwrap().is_none()
    }

    fn has_no_note(&self) -> bool {
        !fs::exists(wait_file(&self.env)).unwrap() && waiting(&self.env).is_none()
    }
}

fn the_old_server_of_a_checkout_is_ended_though_the_lease_names_another() {
    let mut place = Place::new("page-port-own");
    place.dir.write("home/claude-kit-web/server.json", &json!({ "pid": 1, "port": place.port }).to_string());
    place.old_server("stays", "my kit");
    let mut page = place.page();
    place.look_until(&mut page, "the page has the port", || place.has_page());
    assert!(!place.is_alive() && place.has_no_note());
    page.leave();
}

fn the_old_server_of_a_published_copy_may_end_by_itself_and_is_ended_when_it_does_not() {
    let mut place = Place::new("page-port-sealed");
    place.old_server("leaves", "runtime/aaa1111");
    let mut page = place.page();
    place.look_until(&mut page, "the page has the port", || place.has_page());
    assert!(place.started[0].wait().unwrap().success(), "it was not ended");
    page.leave();

    place.old_server("stays", "runtime/aaa1111");
    let (mut page, since) = (place.page(), Instant::now());
    place.look_until(&mut page, "the page has the port", || place.has_page());
    assert!(since.elapsed() >= SHORT.by_itself && !place.is_alive());
    page.leave();
}

fn a_step_back_and_a_step_forward_again_end_with_the_page() {
    let mut place = Place::new("page-port-steps");
    for step in ["first", "after the step back"] {
        place.old_server("stays", "my kit");
        let mut page = place.page();
        place.look_until(&mut page, step, || place.has_page());
        page.leave();
        assert!(!place.has_page(), "{step}: the port is given back");
    }
}

fn another_program_is_left_alone_and_named_until_it_goes() {
    let mut place = Place::new("page-port-other");
    let kit = place.dir.path("my kit");
    let script = format!("{kit}/server/index.mjs");
    let other = place.dir.path("runtime");
    for (role, program, script, says) in [
        ("stays", "other", script.as_str(), kit.as_str()),
        ("stays", "node", "elsewhere/index.mjs", kit.as_str()),
        ("foreign-pid", "node", script.as_str(), kit.as_str()),
        ("stays", "node", script.as_str(), other.as_str()),
        ("silent", "node", script.as_str(), kit.as_str()),
    ] {
        let case = format!("{role} {program} {script} {says}");
        let pid = place.start(role, program, script, says);
        let mut page = place.page();
        place.look_until(&mut page, &case, || waiting(&place.env).is_some());
        let since = Instant::now();
        page.look();
        assert!(since.elapsed() < SLOW_LOOK, "{case}: a look took {:?}", since.elapsed());
        for _ in 0..20 {
            page.look();
            thread::sleep(LOOK);
        }
        assert!(place.is_alive(), "{case}: it was ended");
        let line = waiting(&place.env).unwrap();
        let named = format!("waits for port {}, held by {program}{} (process {pid})", place.port, std::env::consts::EXE_SUFFIX);
        assert!(line.contains(&named) && line.contains("left alone"), "{case}: {line}");

        let last = place.started.last_mut().unwrap();
        last.kill().unwrap();
        last.wait().unwrap();
        place.look_until(&mut page, &case, || place.has_page());
        assert!(place.has_no_note(), "{case}: the note stays");
        page.leave();
    }
}

fn a_note_goes_with_the_service_that_wrote_it() {
    let mut place = Place::new("page-port-note");
    place.start("stays", "other", "", "");
    let mut page = place.page();
    place.look_until(&mut page, "the note", || waiting(&place.env).is_some());
    page.leave();
    assert!(place.has_no_note() && place.is_alive());

    let gone = PageWait { port: place.port, program: "other".into(), pid: 1, why: String::new(), by: u32::MAX - 3 };
    fs::write(wait_file(&place.env), serde_json::to_string(&gone).unwrap()).unwrap();
    assert_eq!(waiting(&place.env), None, "its service is gone");
}

fn main() -> ExitCode {
    if let Ok(role) = std::env::var(ROLE) {
        stand_in(&role);
        return ExitCode::SUCCESS;
    }
    let cases: [(&str, fn()); 5] = [
        ("checkout", the_old_server_of_a_checkout_is_ended_though_the_lease_names_another),
        ("published copy", the_old_server_of_a_published_copy_may_end_by_itself_and_is_ended_when_it_does_not),
        ("back and forward", a_step_back_and_a_step_forward_again_end_with_the_page),
        ("another program", another_program_is_left_alone_and_named_until_it_goes),
        ("note", a_note_goes_with_the_service_that_wrote_it),
    ];
    for (name, case) in cases {
        case();
        println!("{name} ... ok");
    }
    println!("test result: ok. {} passed", cases.len());
    ExitCode::SUCCESS
}
