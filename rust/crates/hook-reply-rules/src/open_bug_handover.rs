//! Whether a closing reply hands the maintainer something to try while a bug is open (hooks/lib/open-bug-handover.mjs).

pub const UAT_LEADS: &[&str] = &["To fly", "To try", "To look at", "UAT"];

/// The open bug a reply is judged against.
#[derive(Clone, Copy, Debug)]
pub struct Bug<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// The files the bug names that the landing touched.
    pub matched: &'a [String],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocking {
    /// The reply offers something to try: a waiver or a fix is needed.
    Handover,
    /// The reply hands nothing over and never says the bug is open.
    Unmentioned,
}

/// True when a line led by one of `UAT_LEADS` is followed by text (`UAT_LINE`).
pub fn has_uat_line(_reply: &str) -> bool {
    todo!()
}

/// True when the reply asks him to try anything.
pub fn offers_to_try(_reply: &str) -> bool {
    todo!()
}

/// The reason of a `[no-test: <reason>]` tag, "" without one.
pub fn no_test_reason(_reply: &str) -> String {
    todo!()
}

pub fn hands_nothing_over(reply: &str) -> bool {
    !no_test_reason(reply).is_empty() && !offers_to_try(reply)
}

/// True when the reply cites the bug's id or says what its title says.
pub fn names_bug(_reply: &str, _bug: &Bug) -> bool {
    todo!()
}

/// Each offer to try, as the sentence it opens.
pub fn offer_sentences(_reply: &str) -> Vec<String> {
    todo!()
}

/// True when every offer names the kit's own web UI and shares no word with the landing.
pub fn offers_only_elsewhere(_reply: &str, _landing_text: &str) -> bool {
    todo!()
}

/// `None` when the reply may pass for that open bug.
pub fn still_blocking(_reply: &str, _bug: &Bug, _landed_subjects: &str) -> Option<Blocking> {
    todo!()
}
