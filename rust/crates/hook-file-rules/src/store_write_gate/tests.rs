use super::*;
use hook_core::testing::TempDir;
use serde_json::json;

fn store() -> TempDir {
    let temp = TempDir::new("store-write");
    temp.write(".ai/config.yml", "roadmap_mode: generated\nids:\n  key: ZZ\n");
    temp.write(".ai/tickets/_TEMPLATE.md", "x");
    for (dir, name) in [("tickets/archive", "ZZ-T002-y.md"), ("decisions", "ZZ-D001-x.md"), ("questions", "ZZ-Q001-x.md")] {
        temp.write(&format!(".ai/{dir}/{name}"), "---\nid: x\n---\n");
    }
    temp
}

fn judge(temp: &TempDir, below: &str, input: Option<&Value>) -> Option<Violation> {
    let file = temp.path(below);
    store_write_violation(&file, Path::new(&file).exists(), input)
}

#[test]
fn a_hand_creation_or_fixed_file_is_refused_with_its_command() {
    let temp = store();
    for (below, command) in [
        (".ai/decisions/ZZ-D009-x.md", "t decide"),
        (".ai/tickets/ZZ-T009-x.md", "t new"),
        (".ai/notes/ZZ-N009-x.md", "t note"),
        (".ai/questions/ZZ-Q009-x.md", "t question"),
        (".ai/epics/ZZ-E009-x.md", "t epic"),
        (".ai/requests/ZZ-R009-x.md", "t request"),
        (".ai/inbox/x.md", "cap"),
        (".ai/resolved/x.md", "cap --done"),
        (".ai/SESSION.md", "t session"),
        (".ai/tickets/INDEX.md", "index-tickets"),
        (".ai/ROADMAP.md", "index-tickets"),
        (".ai/agents.jsonl", "hook"),
    ] {
        let found = judge(&temp, below, None).unwrap_or_else(|| panic!("{below} passed"));
        assert!(found.command.contains(command), "{below}: {}", found.command);
    }
}

#[test]
fn a_change_to_an_existing_item_names_its_verbs() {
    let temp = store();
    for (below, command) in [
        (".ai/tickets/archive/ZZ-T002-y.md", "t link / t unlink"),
        (".ai/decisions/ZZ-D001-x.md", "t revise"),
        (".ai/questions/ZZ-Q001-x.md", "t resolve"),
    ] {
        let found = judge(&temp, below, None).unwrap();
        assert!(found.command.contains(command) && found.why.contains("KIT-D120"), "{below}");
    }
}

#[test]
fn templates_config_and_non_store_paths_pass() {
    let temp = store();
    temp.write("plain/.ai/decisions/y.md", "y");
    for below in [".ai/tickets/_TEMPLATE.md", ".ai/config.yml", "src/tickets.mjs", "decisions/x.md", "plain/.ai/decisions/x.md"] {
        assert_eq!(judge(&temp, below, None), None, "{below}");
    }
    assert_eq!(store_write_violation("", false, None), None);
}

#[test]
fn an_edit_of_a_ticket_names_the_one_verb_for_the_part() {
    let temp = store();
    let ticket = ".ai/tickets/ZZ-T003-z.md";
    temp.write(ticket, "---\nid: ZZ-T003\nstatus: todo\n---\n\n## Description\nwrong sha 6f21f8e\n\n## Acceptance Criteria\n- [ ] one\n\n## Plan\n1. step\n\n## Notes\nnote text\n");
    for (old, part, command) in [
        ("wrong sha 6f21f8e", "Description", "t edit ZZ-T003 --section Description --file"),
        ("status: todo", "frontmatter", "t status ZZ-T003 <state>"),
        ("- [ ] one", "Acceptance Criteria", "t criterion ZZ-T003"),
        ("1. step", "Plan", "t edit ZZ-T003 --section Plan --file"),
        ("note text", "Notes", "t notes ZZ-T003 \"<prose>\""),
    ] {
        let input = json!({ "old_string": old, "new_string": "x" });
        let exact = judge(&temp, ticket, Some(&input)).unwrap().exact.unwrap_or_else(|| panic!("{old}"));
        assert!(exact.part == part && exact.command.starts_with(command), "{old}: {exact:?}");
    }
    for input in [json!({ "old_string": "not in the file" }), json!({ "content": "# x", "old_string": "note text" })] {
        assert_eq!(judge(&temp, ticket, Some(&input)).unwrap().exact, None, "{input}");
    }
}
