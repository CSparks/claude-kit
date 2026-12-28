//! The tickets asked for in one query answer as those asked for one by one.

use std::fs;

use hook_session_rules::successor::{open_ticket_status, prime_tickets, ticket_text};
use kit_base::Env;
use kit_store::cache::testing::hydrated;

const IDS: [&str; 5] = ["T-T001", "T-T002", "T-T003", "T-T404", "T-T001"];

fn write(root: &str, path: &str, text: &str) {
    let file = std::path::Path::new(root).join(path);
    fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    fs::write(file, text).expect("the fixture file");
}

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("kit-primed-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the temp folder is writable");
    dir.to_string_lossy().replace('\\', "/")
}

fn ticket(id: &str, status: &str) -> String {
    format!("---\nid: {id}\nstatus: {status}\n---\n\n## Notes\n{id} {status}\n")
}

fn answers(env: &Env, root: &str) -> Vec<(Result<Option<String>, String>, Result<Option<String>, String>)> {
    IDS.iter().map(|id| (open_ticket_status(env, root, id), ticket_text(env, root, id))).collect()
}

fn one_by_one_and_primed(env: &Env, root: &str, ids: &[&str]) {
    let apart = answers(&env.for_event(), root);
    let together = env.for_event();
    prime_tickets(&together, root, ids);
    assert_eq!(answers(&together, root), apart);
}

#[test]
fn a_primed_event_answers_as_one_that_asks_each_ticket() {
    let root = scratch("store");
    write(&root, ".ai/config.yml", "ids:\n  key: \"T\"\n");
    write(&root, ".ai/tickets/T-T001-a.md", &ticket("T-T001", "doing"));
    write(&root, ".ai/tickets/archive/T-T002-b.md", &ticket("T-T002", "done"));
    write(&root, ".ai/tickets/T-T003-c.md", &ticket("T-T003", "todo"));
    write(&root, ".ai/tickets/archive/T-T003-c-old.md", &ticket("T-T003", "done"));
    let env = hydrated(&root);
    let found = answers(&env.for_event(), &root);
    assert_eq!(found[0].0, Ok(Some("doing".to_string())));
    assert_eq!(found[1].0, Ok(None));
    one_by_one_and_primed(&env, &root, &IDS);
    // Ids the query was not given are still looked up.
    one_by_one_and_primed(&env, &root, &IDS[..1]);
    one_by_one_and_primed(&env, &root, &[]);
}

#[test]
fn a_database_that_cannot_answer_is_reported_by_the_lookup() {
    let root = scratch("unanswered");
    write(&root, ".ai/tickets/T-T001-a.md", &ticket("T-T001", "doing"));
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_DB", &format!("{root}/no-such.sqlite"));
    assert!(open_ticket_status(&env.for_event(), &root, "T-T001").is_err());
    one_by_one_and_primed(&env, &root, &IDS);
}

#[test]
fn a_folder_without_tickets_holds_none() {
    let root = scratch("bare");
    one_by_one_and_primed(&Env::from_process(), &root, &IDS);
}
