//! Command lines sent to the service: the answer and what is written are those of the program that ran them before.

mod common;

use std::thread;
use std::time::Duration;

use common::Service;
use hook_service::lease::{Place, DIR_ENV};
use kit_base::Env;
use kit_service_link::command::{ask, Served};
use kit_store::command::{Answer, Call};

const NOW: i64 = 1_798_600_000_000;
const TICKET: &str = "---\nid: KIT-T001\ntitle: \"The till\"\nstatus: todo\ntype: chore\npriority: low\n---\n\n# KIT-T001 The till\n\n## Notes\n\n## Comments\n\n## History\n";
const ASKERS: usize = 12;

struct Shop {
    service: Service,
    place: Place,
}

fn shop() -> Shop {
    let service = Service::with(Vec::new(), |_, _| Vec::new());
    service.dir.write("repo/.ai/tickets/KIT-T001-the-till.md", TICKET);
    let place = Place::of(&Env::from_pairs([(DIR_ENV, service.dir.path("lease").as_str())]));
    place.create().unwrap();
    place.write(&service.lease(), Duration::ZERO).unwrap();
    Shop { service, place }
}

impl Shop {
    fn call(&self, session: &str, words: &[&str]) -> Call {
        let dir = &self.service.dir;
        let mut env = Env::from_process();
        for (name, value) in [
            (DIR_ENV, self.place.dir()),
            ("CLAUDE_KIT_REGISTRY", &dir.path("registry.json")),
            ("CLAUDE_KIT_DB", &dir.path("kit.db")),
            ("CLAUDE_KIT_CACHE_DIR", &dir.path("cache")),
            ("CLAUDE_KIT_CODE_INDEX_DIR", &dir.path("index")),
            ("CLAUDE_KIT_BUILD_SLOT_DIR", &dir.path("slots")),
            ("CLAUDE_KIT_RUNTIME", &dir.path("runtime")),
            ("CLAUDE_KIT_BUG_STORE", &dir.path("repo")),
            ("CLAUDE_HOME", &dir.path("home")),
            ("CLAUDE_CODE_SESSION_ID", session),
            ("CLAUDECODE", "1"),
        ] {
            env.set(name, value);
        }
        env.remove("CLAUDE_KIT_LIVE");
        Call::new(words.iter().map(|word| word.to_string()).collect(), dir.path("repo/src"), env, self.service.server.host.kit_root.clone(), NOW)
    }

    fn served(&self, name: &str, words: &[&str]) -> Answer {
        match ask(name, &self.call("s1", words)) {
            Served::Answered(answer) => answer,
            other => panic!("{name} {words:?}: {other:?}"),
        }
    }

    fn ticket(&self) -> String {
        std::fs::read_to_string(self.service.dir.path("repo/.ai/tickets/KIT-T001-the-till.md")).unwrap()
    }
}

#[test]
fn a_question_has_the_answer_its_program_gives() {
    let shop = shop();
    let lines: [(&str, fn(&Call) -> Option<Answer>, &[&str]); 9] = [
        ("code-graph", kit_graph::run, &["--query", "defines", "nothing_of_this_name"]),
        ("q", kit_q::entry::run, &["show", "KIT-T001"]),
        ("q", kit_q::entry::run, &["code", "The till", "--dir", "../.ai/tickets/KIT-T001-the-till.md"]),
        ("q", kit_q::entry::run, &["lines", "../.ai/config.yml", "--range", "1-2"]),
        ("q", kit_q::entry::run, &["show", "KIT-T999"]),
        ("q", kit_q::entry::run, &["gates", "nothing"]),
        ("t", kit_t::run, &["--help"]),
        ("t", kit_t::run, &["no-such-verb"]),
        ("builds", kit_builds::run, &["--help"]),
    ];
    for (name, run, words) in lines {
        let own = run(&shop.call("s1", words)).unwrap();
        assert_eq!(shop.served(name, words), own, "{name} {words:?}");
        assert!(!(own.stdout.is_empty() && own.stderr.is_empty()), "{name} {words:?} says nothing");
    }
    assert!(shop.served("q", &["show", "KIT-T001"]).stdout.contains("The till"));
    assert_eq!(ask("q", &shop.call("s1", &["no-such-verb"])), Served::HandedOver);
}

#[test]
fn a_change_is_made_in_the_callers_project_and_once() {
    let shop = shop();
    shop.service.dir.write("repo/src/words.md", "From a file beside the caller.\n");
    let noted = shop.served("t", &["notes", "KIT-T001", "--file", "words.md"]);
    assert!(noted.code == 0 && shop.ticket().matches("From a file beside the caller.").count() == 1, "{noted:?}");
    let caught = shop.served("cap", &["note", "The drawer sticks"]);
    let inbox: Vec<_> = std::fs::read_dir(shop.service.dir.path("repo/.ai/inbox")).unwrap().flatten().filter(|entry| entry.path().is_file()).collect();
    assert!(caught.code == 0 && inbox.len() == 1, "{caught:?} {inbox:?}");
}

#[test]
fn many_callers_at_once_lose_nothing() {
    let shop = shop();
    thread::scope(|scope| {
        for asker in 0..ASKERS {
            let shop = &shop;
            scope.spawn(move || {
                let said = format!("said by {asker}.");
                let served = ask("t", &shop.call(&format!("s{asker}"), &["comment", "KIT-T001", &said, "--author", "till"]));
                assert!(matches!(&served, Served::Answered(answer) if answer.code == 0), "{served:?}");
            });
        }
    });
    let ticket = shop.ticket();
    assert!((0..ASKERS).all(|asker| ticket.matches(&format!("said by {asker}.")).count() == 1), "{ticket}");
}

#[test]
fn a_leaving_service_runs_nothing() {
    let shop = shop();
    shop.service.server.leave();
    assert_eq!(ask("t", &shop.call("s1", &["notes", "KIT-T001", "Too late"])), Served::Not);
    assert!(!shop.ticket().contains("Too late"));
}

#[test]
fn a_line_that_runs_a_program_is_refused_here_too() {
    let shop = shop();
    let words = ["--run".to_string(), "echo x".to_string()];
    let body = serde_json::json!({ "args": words, "cwd": shop.service.dir.path("repo"), "env": {} }).to_string();
    for (name, status) in [("builds", 409), ("publish", 404), ("", 404)] {
        assert_eq!(hook_service::command::answer("/kit", name, &body).status, status, "{name}");
    }
    assert_eq!(hook_service::command::answer("/kit", "t", "{").status, 400);
}
