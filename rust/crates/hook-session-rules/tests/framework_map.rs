//! The framework's map as a start shows it, on a framework of any name.

use hook_core::testing::TempDir;
use hook_session_rules::framework_map::{rows_about, start_lines, ROWS_BYTES};

const CONTRACT: &str = "---\nname: demo-engine\ntitle: the contract\ndetect:\n  submodule: demo-engine\n  paths:\n    - demo-engine/src\nlessons: demo-engine/docs/LESSONS.md\ncrates: demo-engine/docs/CRATES.md\n---\n\n**Purpose — a fast\nstart.** Because of a long reason.\n\n**Parts.**\n- **One part, one home.** Another reason, with **stress** inside.\n";
const MAP: &str = "# Start\n\n| Work | Use | Read first | Words |\n| --- | --- | --- | --- |\n| Roads | `de-roads` | `docs/ROADS.md` | road, roads, cross road |\n| Sound | `de-sound` | `docs/SOUND.md` | sound, low-pass |\n";

fn project(label: &str, map: Option<&str>) -> TempDir {
    let dir = TempDir::new(label);
    dir.write("kit/frameworks/demo-engine.md", CONTRACT);
    dir.write("game/demo-engine/src/lib.rs", "");
    dir.write("game/demo-engine/docs/CRATES.md", "| `de-roads` | roads |\n");
    if let Some(map) = map {
        dir.write("game/demo-engine/docs/START.md", map);
    }
    dir
}

fn start(dir: &TempDir) -> String {
    start_lines(&dir.path("game"), &dir.path("kit")).join("\n")
}

#[test]
fn a_project_is_told_its_framework_the_rule_the_map_and_the_contracts_rules() {
    let text = start(&project("map-whole", Some(MAP)));
    assert!(text.starts_with("--- THIS PROJECT USES demo-engine ---\n  Common problems always go through demo-engine and improve it; only unique code stays"), "{text}");
    for wanted in [
        "paths in demo-engine/; the map is demo-engine/docs/START.md",
        "\n  - Roads: de-roads. Read docs/ROADS.md.\n  - Sound: de-sound. Read docs/SOUND.md.\n",
        "demo-engine/docs/CRATES.md (crate index)",
        "Its contract binds here: Purpose — a fast start; Parts; One part, one home. In full: ",
    ] {
        assert!(text.contains(wanted), "no {wanted:?} in {text}");
    }
    assert!(!text.contains("long reason") && !text.contains("stress"), "{text}");
    assert!(!text.contains("LESSONS.md"), "the ledger is not there: {text}");
}

#[test]
fn a_framework_without_a_map_says_so_in_one_line() {
    let text = start(&project("map-none", None));
    assert_eq!(text.matches("no map").count(), 1, "{text}");
    assert!(text.contains("demo-engine/docs/START.md is missing"), "{text}");
    assert!(text.contains("Common problems always go through demo-engine"), "{text}");
}

#[test]
fn a_project_without_a_framework_is_told_nothing() {
    let dir = project("map-other", Some(MAP));
    dir.write("web/src/lib.rs", "");
    assert_eq!(start_lines(&dir.path("web"), &dir.path("kit")), Vec::<String>::new());
    assert!(rows_about(&dir.path("web"), &dir.path("kit"), "the road").is_empty());
}

#[test]
fn a_long_map_is_shown_to_a_bound_and_the_rest_counted() {
    let rows: String = (0..100).map(|n| format!("| Work {n} | `de-{n}` {} | `docs/A.md` | w{n} |\n", "x".repeat(60))).collect();
    let text = start(&project("map-long", Some(&rows)));
    let shown = text.lines().filter(|line| line.starts_with("  - Work")).count();
    assert!(text.contains(&format!("… {} more in demo-engine/docs/START.md", 100 - shown)), "{text}");
    assert!(shown > 1 && text.len() < ROWS_BYTES + 1500, "{shown} rows, {} bytes", text.len());
}

#[test]
fn a_text_is_about_the_rows_whose_words_it_says() {
    let dir = project("map-words", Some(MAP));
    let about = |text: &str| -> Vec<String> {
        rows_about(&dir.path("game"), &dir.path("kit"), text).into_iter().map(|found| found.row.work).collect()
    };
    assert_eq!(about("Widen the ROADS."), ["Roads"]);
    assert_eq!(about("A low-pass sound beside the road"), ["Sound", "Roads"]);
    for silent in ["Broaden it", "the road-generator project", "see src/road/mod.rs", "`road`", "[paths: road]", "roadside"] {
        assert!(about(silent).is_empty(), "{silent}");
    }
}
