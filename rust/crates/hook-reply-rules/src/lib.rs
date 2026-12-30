//! What the Stop hooks read in a closing reply and in the commits a turn landed. One module per JavaScript file of
//! `hooks/lib/`, under the same name.

mod js;

pub mod announced_landings;
pub mod asked_detect;
pub mod asked_notice;
pub mod asked_notify;
pub mod asked_page;
pub mod asked_scan;
pub mod asked_store;
pub mod bare_ids;
pub mod closing_reply;
pub mod filing;
pub mod gate_strictness;
pub mod landed_commits;
pub mod latest_message;
pub mod open_bug_handover;
pub mod open_fault_report;
pub mod open_work;
pub mod option_question;
pub mod project_name;
pub mod prose_ask;
pub mod prose_ask_rewording;
pub mod question_audits;
pub mod question_bundle;
pub mod question_text;
pub mod quiet_advice;
pub mod receipt_lines;
pub mod reflog;
pub mod red_by_design_match;
pub mod red_test_report;
pub mod stop;
pub mod stop_rules_config;
pub mod turn_transcript;
pub mod wait_offer;
