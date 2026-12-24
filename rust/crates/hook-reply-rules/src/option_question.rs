//! A closing question that offers named options, or opens with "Which" / "What do you want", written in prose
//! (hooks/lib/option-question.mjs).

use std::collections::HashSet;

use crate::js::{lookaround, pattern};

const CLOSING_WINDOW: usize = 3;
const MIN_OPTIONS: usize = 2;
const OFFERING: &str = "a closing question offering options";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionQuestion {
    pub sentence: String,
    pub phrase: String,
    /// It asks his view rather than a pick among options.
    pub discussable: bool,
}

fn lettered(text: &str) -> bool {
    let label = lookaround!(r"^\s*(?:[-*•]\s+)?(?:\*\*|__)?(?:option\s+)?\(?([A-Ea-e])[.):](?=\s|\*|_)");
    let labels: HashSet<String> = text
        .split('\n')
        .filter_map(|line| label.captures(line).ok().flatten()?.get(1).map(|m| m.as_str().to_lowercase()))
        .collect();
    let named: HashSet<String> =
        pattern!(r"(?i)\boption ([A-Ea-e1-5])\b").captures_iter(text).map(|m| m[1].to_lowercase()).collect();
    (labels.len() >= MIN_OPTIONS && labels.contains("a")) || named.len() >= MIN_OPTIONS
}

fn listed(text: &str, item: &regex::Regex) -> bool {
    text.split('\n').filter(|line| item.is_match(line)).count() >= MIN_OPTIONS
}

fn numbered(text: &str) -> bool {
    listed(text, pattern!(r"^\s*\d{1,2}[.)]\s"))
}

fn ordinal(text: &str) -> bool {
    numbered(text) || listed(text, pattern!(r"^\s*[-*•]\s+(?:\*\*|__)[^*_\n]+(?:\*\*|__)"))
}

/// An "or" counts as a choice except inside a series the question runs on past.
fn choosing(sentence: &str) -> bool {
    if pattern!(r"(?i)\b(?:which|prefer|pick|choose|closest|option|approach|direction|go with|better)\b").is_match(sentence) {
        return true;
    }
    let mid_series = pattern!(r"(?i)\b[\w'-]+(?:,\s+[\w'-]+(?:\s[\w'-]+)?)+,?\s+or\s+[\w'-]+\s+\w");
    let auxiliary_lead = pattern!(
        r#"(?i)^[\s*_(["']*(?:so,? |and )?(?:is|are|was|were|does|do|did|should|shall|would|will|can|could|may|might|must|has|have|had)\b"#
    );
    pattern!(r"(?i)\bor\b").is_match(sentence) && !(mid_series.is_match(sentence) && !auxiliary_lead.is_match(sentence))
}

/// `own_text` is the reply's own voice (`prose_ask::own_voice`), `segments` its sentences and lines, oldest first.
pub fn option_question_match(own_text: &str, segments: &[String]) -> Option<OptionQuestion> {
    let question_end = pattern!(r#"\?[\s*_)\]"']*$"#);
    let tail = &segments[segments.len().saturating_sub(CLOSING_WINDOW)..];
    let sentence = tail.iter().rev().find(|s| question_end.is_match(s))?;
    let pick = pattern!(r"(?i)\bI(?:'d| would| will)? (?:pick|recommend|suggest|go with|choose|lean)\b|\bmy (?:recommendation|pick)\b|\(Recommended\)")
        .find(own_text);
    let view = |phrase: &str| !pattern!(r"(?i)^which\b").is_match(phrase) && pick.is_none() && !lettered(own_text) && !numbered(own_text);
    let answer = |phrase: &str, discussable: bool| {
        Some(OptionQuestion { sentence: sentence.clone(), phrase: phrase.to_string(), discussable })
    };
    let lead = pattern!(
        r#"(?i)^[\s*_(["']*(?:so,? |and )?(which|what do you (?:want|prefer|think|picture|have in mind)|what would you (?:like|prefer|want)|how do you want)\b"#
    );
    if let Some(found) = lead.captures(sentence) {
        return answer(&found[1], view(&found[1]));
    }
    if let Some(pick) = pick {
        return answer(pick.as_str(), false);
    }
    if lettered(own_text) || (ordinal(own_text) && choosing(sentence)) {
        return answer(OFFERING, view(OFFERING));
    }
    None
}
