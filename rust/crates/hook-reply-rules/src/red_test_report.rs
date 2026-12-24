//! The sentences of a reply or a capture that report failing tests (hooks/lib/red-test-report.mjs).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedReport {
    pub sentence: String,
    pub phrase: String,
}

/// The sentences that name a test and say it fails, oldest first. `raw` reads a capture command as it is, quotes and
/// code included; a reply is read in its own voice.
pub fn red_test_reports(_text: &str, _raw: bool) -> Vec<RedReport> {
    todo!()
}

/// True when the reply says a fix agent already runs or the failure is already owned.
pub fn explains_fix(_text: &str) -> bool {
    todo!()
}
