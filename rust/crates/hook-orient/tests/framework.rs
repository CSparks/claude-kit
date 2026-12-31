//! The start names the project's framework and shows its map, near the top and uncut.

mod common;

use common::{Fixture, NEVER};
use hook_orient::budget::ORIENT_BUDGET_BYTES;
use hook_orient::Orient;

static ORIENT: Orient = Orient { facts: &NEVER, wait: common::PATIENT };

fn start(fixture: &Fixture) -> String {
    fixture.call().env("CLAUDE_KIT_RULES_APART", "1").run(&ORIENT).expect("orients").printed
}

/// A project of the kit's own framework, with a map of `rows` rows and enough open work to have the start cut.
fn game(label: &str, rows: usize) -> Fixture {
    let fixture = Fixture::new(label);
    fixture.git(&["init", "-q"]);
    fixture.dir.write("repo/rapid-game/rust/Cargo.toml", "");
    fixture.dir.write("repo/rapid-game/docs/CRATES.md", "| `rg-a` | a |\n");
    if rows > 0 {
        let map: String = (0..rows).map(|n| format!("| Work {n} | `rg-{n}` {} | `docs/A.md` | w |\n", "x".repeat(90))).collect();
        fixture.dir.write("repo/rapid-game/docs/START.md", &map);
    }
    fixture.dir.write("repo/.ai/ROADMAP.md", &format!("# Roadmap\n{}", format!("- {}\n", "a milestone ".repeat(12)).repeat(60)));
    fixture
}

#[test]
fn the_map_stands_uncut_before_the_first_rule_and_the_start_keeps_its_size() {
    let text = start(&game("framework-map", 13));
    let at = |part: &str| text.find(part).unwrap_or_else(|| panic!("no {part:?} in {text}"));
    assert!(at("Repo: ") < at("--- THIS PROJECT USES rapid-game ---") && at("  - Work 12: ") < at("--- BILL OF WORK REQUIRED"));
    assert_eq!(text.matches("\n  - Work ").count(), 13);
    assert!(!text.contains("--- FRAMEWORK CONTRACT") && text.contains("Asset contract") && text.contains("frameworks"), "{text}");
    assert!(text.len() <= ORIENT_BUDGET_BYTES, "{} bytes", text.len());
}

#[test]
fn a_framework_without_a_map_is_named_and_a_project_without_one_says_nothing() {
    let bare = start(&game("framework-bare", 0));
    assert!(bare.contains("--- THIS PROJECT USES rapid-game ---") && bare.contains("rapid-game/docs/START.md is missing"), "{bare}");
    let fixture = Fixture::new("framework-none");
    fixture.git(&["init", "-q"]);
    assert!(!start(&fixture).contains("THIS PROJECT USES"));
}
