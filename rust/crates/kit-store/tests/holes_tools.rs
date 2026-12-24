//! An agent definition's `tools` read as YAML: what reads as a writer, and that the kit's own definitions read as
//! before.

use kit_store::tickets::tool_list::listed_tools;

const AGENTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../agents");

fn names(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|n| n.to_string()).collect())
}

#[test]
fn every_yaml_form_of_the_list_gives_its_names() {
    for form in [
        "tools: Read, Edit",
        "tools: [Read, Edit]",
        "tools:\n  - Read\n  - Edit",
        "tools:\n- Read\n# a note\n- 'Edit'",
        "tools: \"Read, Edit\" # why",
        "tools: Read,\n  Edit",
        "name: x\ndescription: Use when: unquoted\ntools: Read, Edit\nmodel: opus",
    ] {
        assert_eq!(listed_tools(form), names(&["Read", "Edit"]), "{form:?}");
    }
}

#[test]
fn what_does_not_read_as_a_list_of_names_gives_none() {
    for form in ["", "name: x", "tools:", "tools: '*'", "tools: *", "tools: Read, *", "tools: {a: b}", "tools: [Read, [Edit]]", "tools: [Read", "tools: Read\ntools: Edit", "tools: Read Edit", "tools: Read\n  Edit", "tools: [Read Edit]", "tools: Bash(git add, git commit)"] {
        assert_eq!(listed_tools(form), None, "{form:?}");
    }
}

#[test]
fn the_kits_own_definitions_read_as_the_one_line_form_did() {
    let mut seen = 0;
    for entry in std::fs::read_dir(AGENTS).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap().replace('\r', "");
        let Some(frontmatter) = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---")).map(|(head, _)| head) else { continue };
        let Some(line) = frontmatter.lines().find_map(|l| l.strip_prefix("tools:")) else { continue };
        let split: Vec<String> = line.split(',').map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect();
        assert_eq!(listed_tools(frontmatter), Some(split), "{line}");
        seen += 1;
    }
    assert!(seen > 10, "the definitions were read: {seen}");
}
