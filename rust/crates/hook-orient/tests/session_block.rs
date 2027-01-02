use hook_orient::budget;
use hook_orient::records::{session_block, session_entries};

const ORDER: &str = "Chris decides how to proceed tomorrow: start nothing before that.";

/// A stale heading, then CURRENT STATE with long one-line entries, then old sections.
fn anchor() -> String {
    let filler = "a long account of the work. ".repeat(45);
    let older = "engine detail. ".repeat(60);
    format!(
        "# SESSION HANDOFF\n\nUpdated: 2026-08-04 (interlude shipped) | Branch: master @ origin |\nMODE: old pivot\n\n## CURRENT STATE\n\n\
         - [2027-01-02 05:44] NEWEST {filler}\n- [2027-01-02 05:34] End of day. {ORDER}\n- [2027-01-02 04:44] landed {older}\n\
         - [2027-01-02 03:48] panel {older}\n- [2027-01-02 02:17] last {older}\n\n## OLD SECTION\n\n- [2027-02-01 00:00] not current state\n"
    )
}

#[test]
fn the_newest_entries_print_whole_and_no_old_heading_comes_before_them() {
    let block = session_block(&anchor(), "");
    assert!(block[0].starts_with("--- .ai/SESSION.md") && block[0].contains("newest entries first"), "{}", block[0]);
    assert!(block[1].starts_with("- [2027-01-02 05:44] NEWEST") && block[1].ends_with("the work. "[..9].trim_end()), "{}", block[1]);
    assert!(block[2].ends_with(ORDER), "{}", block[2]);
    assert!(block.iter().all(|line| !line.starts_with("Updated:") && !line.starts_with("MODE") && !line.contains("not current state")));
    assert!(block.last().unwrap().ends_with("full: read .ai/SESSION.md"));
}

#[test]
fn the_newest_entry_prints_past_the_budget_and_continuation_lines_stay_with_it() {
    let long = "word ".repeat(900);
    let entries = session_entries(&format!("# SESSION\n\n- [2026-01-01 10:00] old\n- [2026-01-02 10:00] {long}\n  and then this\n"));
    assert_eq!(entries.len(), 1);
    assert!(entries[0].ends_with("word and then this"), "{}", &entries[0][entries[0].len() - 40..]);
}

#[test]
fn a_file_without_dated_entries_prints_its_first_lines() {
    let block = session_block("# SESSION\n\n## Current state\nworking\n", "");
    assert!(block[0].contains("first lines"), "{}", block[0]);
    assert_eq!(block[1..4], ["# SESSION", "## Current state", "working"]);
}

#[test]
fn the_fitter_never_cuts_the_newest_entry() {
    let text = format!("=== PROJECT ORIENTATION ===\n{}", session_block(&anchor(), "").join("\n"));
    let (fitted, cut) = budget::fit(&text, 100, " — full: f");
    assert!(cut && fitted.contains("- [2027-01-02 05:44] NEWEST"), "{fitted}");
}
