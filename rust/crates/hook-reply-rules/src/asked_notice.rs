//! The text a hook shows the answering session about recorded questions (hooks/lib/asked-notice.mjs).

/// What a notice reads of one recorded question.
#[derive(Clone, Copy, Debug)]
pub struct AskedRecord<'a> {
    pub id: &'a str,
    pub words: &'a str,
    pub project: &'a str,
    /// The text of the newest answer, "" without one; only the answers line reads it.
    pub answer: &'a str,
}

pub fn answer_command(_id: &str) -> String {
    todo!()
}

pub fn dismiss_command(_id: &str) -> String {
    todo!()
}

/// Context for the session right after the questions were recorded.
pub fn recorded_notice(_records: &[AskedRecord]) -> String {
    todo!()
}

/// The line a reply opens with to pass on answers not yet seen.
pub fn answers_line(_records: &[AskedRecord], _page: &str) -> String {
    todo!()
}

/// Whether `line` is one `answers_line` built.
pub fn is_answers_line(_line: &str) -> bool {
    todo!()
}

pub fn answers_notice(_records: &[AskedRecord], _page: &str) -> String {
    todo!()
}

pub fn address_notice(_url: &str) -> String {
    todo!()
}

/// The Stop block text for questions still unanswered.
pub fn pending_notice(_records: &[AskedRecord]) -> String {
    todo!()
}
