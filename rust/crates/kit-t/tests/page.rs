//! The web page's changes to a store go through the code of the `t` verbs.

use std::fs;
use std::path::PathBuf;

use kit_base::Env;
use kit_store::command::Call;
use kit_store::registry::Registry;
use kit_t::page::{acknowledge, add_criterion, comment, criteria_of, move_ticket, new_ticket, set_criterion, words, Moved, Said, Standing};

const CONFIG: &str = "classifications:\n  feature: { routes_to: backlog }\n  question: { routes_to: questions }\nstatuses:\n  flow: [todo, doing, review, done]\n  human_only: [done]\nids:\n  key: \"TST\"\n  pad: 3\n";
const TICKET: &str = "---\nid: TST-T001\ntitle: seed\ntype: feature\nstatus: doing\npriority: high\n---\n\n## Acceptance Criteria\n- [x] first\n- [ ] second\n\n## History\n- [2026-07-23 10:00] (created) feature — seed\n";

struct Store {
    root: PathBuf,
}

impl Store {
    fn new(name: &str) -> Store {
        let root = std::env::temp_dir().join(format!("kit-t-page-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join(".ai/tickets")).unwrap();
        fs::write(root.join(".ai/config.yml"), CONFIG).unwrap();
        fs::write(root.join(".ai/tickets/TST-T001-seed.md"), TICKET).unwrap();
        Store { root }
    }

    fn root(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    fn ticket(&self) -> String {
        fs::read_to_string(self.root.join(".ai/tickets/TST-T001-seed.md")).unwrap()
    }

    fn call(&self) -> Call {
        let mut env = Env::from_process();
        env.set("CLAUDE_KIT_REGISTRY", &self.root.join("registry.json").to_string_lossy());
        env.set("CLAUDE_KIT_TURN_STATE", &self.root.join("turns").to_string_lossy());
        Call::new(Vec::new(), self.root(), env, self.root(), 0)
    }

    fn go(&self, state: &str, judge: impl FnOnce(&Standing) -> Result<Option<Said>, String>) -> Result<Moved, String> {
        move_ticket(&self.call(), Registry::default(), &self.root(), ("TST-T001", state, "by the page"), judge)
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn said(text: &str) -> Option<Said> {
    Some(Said { author: "ann".into(), text: text.into() })
}

#[test]
fn a_move_that_is_refused_writes_nothing_not_even_its_comment() {
    let store = Store::new("refused");
    let human = store.go("done", |_| Ok(said("why")));
    assert!(human.is_err_and(|why| why.contains("--human")));
    assert!(store.go("nowhere", |_| Ok(said("why"))).is_err_and(|why| why.contains("is not a known status")));
    assert!(store.go("review", |_| Err("the page says no".to_string())).is_err_and(|why| why == "the page says no"));
    assert_eq!(store.ticket(), TICKET);
}

#[test]
fn a_move_sees_the_ticket_first_and_puts_its_comment_before_the_status() {
    let store = Store::new("moved");
    let moved = store
        .go("todo", |ticket| {
            assert_eq!((ticket.status.as_str(), ticket.uat.as_str(), ticket.flow.len()), ("doing", "required", 4));
            Ok(said("@bob not yet"))
        })
        .unwrap();
    assert!(moved.from == "doing" && !moved.is_archived && moved.warnings.is_empty());
    assert!(store.ticket().contains("status: todo\n"));
    assert!(store.ticket().ends_with(
        "- [1970-01-01 00:00] (comment) @ann: @bob not yet\n- [1970-01-01 00:00] (status) doing → todo\n- [1970-01-01 00:00] (comment) by the page\n"
    ));
}

#[test]
fn the_verbs_that_share_this_code_print_their_lines() {
    let store = Store::new("verbs");
    fs::write(store.root.join(".ai/tickets/TST-T001-seed.md"), TICKET.replace("type: feature", "type: bug")).unwrap();
    comment(&store.call(), &store.root(), "TST-T001", &said("hello").unwrap()).unwrap();
    let run = |line: &[&str]| {
        let mut call = store.call();
        call.env.set("CLAUDE_KIT_DB", &store.root.join("t.db").to_string_lossy());
        call.args = line.iter().map(|word| word.to_string()).chain(["--root".to_string(), store.root()]).collect();
        kit_t::run(&call).unwrap()
    };
    assert_eq!(run(&["ack", "TST-T001#1", "--agent", "bob"]).stdout, "ack: TST-T001#1 by bob\n");
    assert_eq!(run(&["ack", "TST-T001#1", "--agent", "bob"]).stdout, "ack: TST-T001#1 by bob (already acked)\n");
    let missing = run(&["ack", "TST-T001#4", "--agent", "bob"]);
    assert!(missing.code == 1 && missing.stderr.ends_with("t: TST-T001: no comment #4 (ticket carries 1 comment(s))\n"), "{}", missing.stderr);
    let done = run(&["status", "TST-T001", "done", "--human"]);
    assert_eq!((done.stdout.as_str(), done.code), ("status: TST-T001 doing → done (archived)\n", 0));
    assert!(done.stderr.ends_with(
        "  ⚠ set fixed_commit on this bug: t status TST-T001 done --fixed-commit <sha> (or t link TST-T001 fixed_commit <sha>) — regression tracking needs the fixing commit\n"
    ), "{}", done.stderr);
}

#[test]
fn criteria_are_counted_from_nought_as_the_page_lists_them() {
    let store = Store::new("criteria");
    let (call, root, id) = (store.call(), store.root(), "TST-T001");
    let check = |id: &str, at: usize| set_criterion(&call, &root, id, at, true, None);
    assert_eq!(check(id, 1), Ok("second".into()));
    assert!(check(id, 1).is_err_and(|why| why.contains("is already checked")));
    assert!(check(id, 9).is_err() && check("TST-T9", 0).is_err_and(|why| why.contains("unknown id")));
    assert_eq!(add_criterion(&call, &root, id, "  third "), Ok("third".into()));
    let listed: Vec<(String, bool)> = criteria_of(&store.ticket()).into_iter().map(|one| (one.text, one.is_checked)).collect();
    assert_eq!(listed, [("first".to_string(), true), ("second".into(), true), ("third".into(), false)]);
}

#[test]
fn a_comment_is_read_once_and_a_new_ticket_gets_the_next_id() {
    let store = Store::new("comment");
    let (call, root) = (store.call(), store.root());
    let added = comment(&call, &root, "TST-T001", &said("--human @bob").unwrap()).unwrap();
    assert_eq!((added.number, added.mentions), (1, vec!["bob".to_string()]));
    let read = |reference: &str| acknowledge(&call, &root, reference, "bob");
    assert_eq!(read("TST-T001#1"), Ok(("TST-T001#1".into(), false)));
    assert_eq!(read("TST-T001#1"), Ok(("TST-T001#1".into(), true)));
    assert!(read("TST-T001#2").is_err() && read("../x#1").is_err());

    let known = words(&format!("{root}/.ai"));
    assert_eq!((known.types, known.priorities.len()), (vec!["feature".to_string()], 4));
    let (id, path) = new_ticket(&store.call(), &root, "feature", "Made here", Some("high"), "why").unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(id.starts_with("TST-T") && text.contains("title: Made here\n") && text.contains("priority: high\n") && text.contains("## Description\nwhy\n"));
    assert!(new_ticket(&store.call(), &root, "question", "x", None, "").is_err_and(|why| why.contains("is not a ticket type")));
}
