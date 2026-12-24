//! A closing question that offers named options, or opens with "Which" / "What do you want", written in prose
//! (hooks/lib/option-question.mjs).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionQuestion {
    pub sentence: String,
    pub phrase: String,
    /// It asks his view rather than a pick among options.
    pub discussable: bool,
}

/// `own_text` is the reply's own voice (`prose_ask::own_voice`), `segments` its sentences and lines, oldest first.
pub fn option_question_match(_own_text: &str, _segments: &[String]) -> Option<OptionQuestion> {
    todo!()
}
