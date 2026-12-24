//! The sentences of a reply that ask the maintainer for approval, a decision or an action, or say that work waits on
//! him, in prose (hooks/lib/prose-ask.mjs).

mod exempt;
mod lists;
mod phrases;

use crate::js::{pattern, sentences, squash};
use crate::option_question::option_question_match;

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

pub(crate) fn fences_removed(text: &str) -> String {
    pattern!(r"(?s)```.*?(?:```|$)").replace_all(text, " ").into_owned()
}

/// Fenced code and then blockquote lines removed: what is left is text the writer of the message typed.
pub(crate) fn blocks_removed(text: &str) -> String {
    let unfenced = fences_removed(text);
    pattern!(r"(?m)^[ \t]*>[^\n\r\x{2028}\x{2029}]*").replace_all(&unfenced, " ").into_owned()
}

/// The reply's own voice: fenced and inline code, blockquote lines and double-quoted text removed.
pub fn own_voice(text: &str) -> String {
    let body = blocks_removed(text);
    let body = pattern!(r"`[^`\n]*`").replace_all(&body, " ");
    let body = pattern!(r#""[^"\n]*"|“[^”\n]*”"#).replace_all(&body, " ");
    pattern!(r"\.{2,}").replace_all(&body, "…").into_owned()
}

/// The matched sentences, oldest first.
pub fn prose_ask_matches(text: &str) -> Vec<ProseAsk> {
    if text.is_empty() {
        return Vec::new();
    }
    let own = own_voice(text);
    let segments: Vec<String> = sentences(&own).into_iter().map(squash).filter(|s| !s.is_empty()).collect();
    let headings = lists::heading_asks(&own);
    let matched = segments.iter().enumerate().filter_map(|(i, sentence)| {
        if exempt::descriptive(sentence) || exempt::relayed_notice(sentence, segments.get(i + 1).map(String::as_str)) {
            return None;
        }
        let (phrase, hard) = phrases::asking_phrase(sentence)?;
        Some(ProseAsk { sentence: sentence.clone(), phrase, hard, discussable: None })
    });
    let headed = |m: &ProseAsk| {
        let lead = pattern!(r"(?i)^[^a-z]+").replace(&m.sentence, "").to_lowercase();
        headings.iter().any(|h| lead.starts_with(&h.phrase.to_lowercase()))
    };
    let mut asks: Vec<ProseAsk> = matched.filter(|m| !headed(m)).collect();
    asks.extend(headings.iter().cloned());
    let closing = option_question_match(&own, &segments).filter(|c| !exempt::descriptive(&c.sentence));
    if lists::uat_invitation_only(text, &own, &asks, closing.as_ref()) {
        return Vec::new();
    }
    let Some(closing) = closing else {
        return asks;
    };
    let scope_wait = pattern!(
        r"(?i)\b(?:before|until) I (?:scope|start|build|plan|write|draft|begin|dispatch|commit)\b|\bonce you (?:answer|reply|pick|choose|decide)\b"
    );
    let discussable = closing.discussable && !asks.iter().any(|m| m.hard) && !scope_wait.is_match(&own);
    asks.retain(|m| m.sentence != closing.sentence);
    asks.push(ProseAsk { sentence: closing.sentence, phrase: closing.phrase, hard: true, discussable: Some(discussable) });
    asks
}

/// The matched sentences only.
pub fn prose_asks(text: &str) -> Vec<String> {
    prose_ask_matches(text).into_iter().map(|m| m.sentence).collect()
}

/// True when a sentence says work waits on him.
pub fn has_hard_ask(text: &str) -> bool {
    prose_ask_matches(text).iter().any(|m| m.hard)
}
