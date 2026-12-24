//! Which red-test reports of a closing reply name a listed test (hooks/lib/red-by-design-match.mjs). The list is
//! `kit_store::questions::red_by_design::read_entries`.

use kit_store::questions::red_by_design::RedEntry;

use crate::red_test_report::RedReport;

/// True when `text` names a listed test.
pub fn names_listed_test(_text: &str, _entries: &[RedEntry]) -> bool {
    todo!()
}

/// The reports that name no listed test.
pub fn unlisted_reports(_reports: Vec<RedReport>, _raw_text: &str, _entries: &[RedEntry]) -> Vec<RedReport> {
    todo!()
}
