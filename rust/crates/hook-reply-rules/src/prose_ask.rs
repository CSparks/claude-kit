//! The sentences of a reply that ask the maintainer for approval, a decision or an action, or say that work waits on
//! him, in prose (hooks/lib/prose-ask.mjs).

/// One matched sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProseAsk {
    pub sentence: String,
    /// The words that matched.
    pub phrase: String,
    /// The sentence says work waits on him.
    pub hard: bool,
    /// Set only on the closing option question: it asks his view, and the reply holds no pick, options or wait phrase.
    pub discussable: Option<bool>,
}

/// The reply's own voice: fenced and inline code, blockquote lines and double-quoted text removed.
pub fn own_voice(_text: &str) -> String {
    todo!()
}

/// The matched sentences, oldest first.
pub fn prose_ask_matches(_text: &str) -> Vec<ProseAsk> {
    todo!()
}

/// The matched sentences only.
pub fn prose_asks(text: &str) -> Vec<String> {
    prose_ask_matches(text).into_iter().map(|m| m.sentence).collect()
}

/// True when a sentence says work waits on him.
pub fn has_hard_ask(text: &str) -> bool {
    prose_ask_matches(text).iter().any(|m| m.hard)
}
