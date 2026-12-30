//! Cases of the JavaScript tests that need no fixture.

use std::cmp::Ordering;

use serde_json::json;

use crate::tickets::check_fault::with_context;
use crate::tickets::frontmatter::{comment_of, field, list_field, scalar, strip_comment};
use crate::tickets::id_utils::{compare_ids, format_item_id, id_from_filename};
use crate::tickets::js_text::{date_parse, iso_string};
use crate::tickets::md_body::stamp;
use crate::tickets::model_refresh_paths::{refresh_path_allowed, refresh_paths_tag};
use crate::tickets::model_tag::{model_display, tag_description};
use crate::tool_writes::{is_main_thread, same_writer_id, writer_agent, writer_id, writer_session};

#[test]
fn a_comment_only_value_reads_empty() {
    let fm = "supersedes:   # ticket id this one RETIRES\nfiles: []   # paths";
    assert_eq!(field(fm, "supersedes"), "");
    assert!(list_field(fm, "files").is_empty());
    assert_eq!(field("superseded_by: KIT-T042  # retired", "superseded_by"), "KIT-T042");
    assert_eq!(strip_comment("\"a # b\""), "\"a # b\"");
    assert_eq!(strip_comment("value # comment"), "value ");
    assert_eq!(field("title: hello\r\nstatus: todo\r", "status"), "todo");
}

#[test]
fn a_value_that_would_be_cut_is_quoted_and_a_cut_one_is_named() {
    for title in ["Road #3 first", "a \"b\" #3", "C# and a#b", "plain"] {
        assert_eq!(field(&format!("title: {}", scalar(title)), "title"), title);
    }
    assert!(scalar("Road #3") == "\"Road #3\"" && scalar("C# a#b") == "C# a#b");
    assert_eq!(comment_of("title: Road #3 first\r\nx: 1", "title"), Some("#3 first"));
    assert_eq!((comment_of("title: \"Road #3\"", "title"), comment_of("x: 1", "title")), (None, None));
}

#[test]
fn ids_order_and_format_by_value() {
    assert_eq!(compare_ids("HOD-T1000", "HOD-T999"), Ordering::Greater);
    assert_eq!(compare_ids("HOD-T9", "HOD-T10"), Ordering::Less);
    assert_eq!(compare_ids("HOD-D9", "HOD-T1"), Ordering::Less);
    assert_eq!(format_item_id("HOD", "tickets", 1, 3), "HOD-T001");
    assert_eq!(format_item_id("HOD", "epics", 1000, 3), "HOD-E1000");
    assert_eq!(id_from_filename("S2-T001-a.md"), "S2-T001");
}

#[test]
fn a_stamped_capture_is_identified_by_its_whole_stem() {
    assert_eq!(id_from_filename("specimen-20261217-185842.md"), "specimen-20261217-185842");
    assert_eq!(id_from_filename("KIT-T100-20261217-185842.md"), "KIT-T100");
    assert_eq!(id_from_filename("specimen-20261217.md"), "specimen-20261217");
}

#[test]
fn dates_read_and_print() {
    let ms = date_parse("2026-06-10T13:42:07.009Z").unwrap();
    assert_eq!(iso_string(ms), "2026-06-10T13:42:07.009Z");
    assert_eq!(stamp(ms), "2026-06-10 13:42");
    assert_eq!(date_parse("2026-06-10T15:00:00+02:00"), date_parse("2026-06-10T13:00:00Z"));
    assert_eq!(date_parse("soon"), None);
}

#[test]
fn a_model_tag_is_replaced_and_an_authors_bracket_kept() {
    assert_eq!(model_display("claude-fable-5-1", None), "Fable 5.1");
    assert_eq!(tag_description("Build it", "Opus 5", None), "[Opus 5] Build it");
    assert_eq!(tag_description("[gpt-5] do", "Opus 5", None), "[Opus 5] do");
    assert_eq!(tag_description("[CRX-T024] fix", "Opus 5", None), "[Opus 5] [CRX-T024] fix");
    assert_eq!(tag_description("Build it", "", None), "Build it");
}

#[test]
fn writers_are_one_by_agent_or_by_session() {
    assert_eq!(writer_id("s", "a"), "s|a");
    assert_eq!(writer_id("", "a"), "");
    assert_eq!((writer_session("s|a"), writer_agent("s|a")), ("s", "a"));
    assert!(is_main_thread("s|") && !is_main_thread("s|a"));
    assert!(same_writer_id("s|a", "t|a") && !same_writer_id("s|", "t|"));
}

#[test]
fn only_the_reassessment_paths_pass() {
    assert!(refresh_path_allowed("research/x.md") && refresh_path_allowed(".ai/config.yml"));
    assert!(!refresh_path_allowed("research/../hooks/a.mjs") && !refresh_path_allowed(".ai/decisions"));
    assert_eq!(refresh_paths_tag(), "[paths: research/, .ai/decisions/, .ai/config.yml, .ai/model-lineup.json]");
}

#[test]
fn the_fault_text_joins_the_hooks_own_output() {
    let added = |output: &str| with_context(output, "PreToolUse", "T");
    assert_eq!(added(""), json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": "T"}}).to_string());
    assert_eq!(
        added(r#"{"a":1,"hookSpecificOutput":{"additionalContext":"own","x":2}}"#),
        r#"{"a":1,"hookSpecificOutput":{"additionalContext":"own\nT","x":2}}"#
    );
    assert_eq!(added("plain"), "plain\nT\n");
    assert_eq!(added("5"), "5\nT\n");
    assert_eq!(added("null\n"), "null\nT\n");
    assert_eq!(added("[]"), "[]");
}
